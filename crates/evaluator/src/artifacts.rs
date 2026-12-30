use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sintera_domain::{
    AgentSession, AgentSessionState, DomainError, DomainResult, ErrorCode, OffsetDateTime, Run,
    RunState, Task, TaskRole, TaskState,
};

use crate::model::{
    ArtifactHash, ReviewDecision, ReviewRecord, candidate_mismatch, canonical_hash, encode_hex,
    validate_hex, validate_relative_path,
};

const MAX_ARTIFACT_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrajectoryDocument {
    schema_version: String,
    id: String,
    run_id: String,
    task_id: String,
    session_id: String,
    attempt: u64,
    provider: String,
    model: String,
    harness: String,
    candidate_revision: String,
    #[serde(with = "time::serde::rfc3339")]
    started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    ended_at: OffsetDateTime,
    messages: Vec<TrajectoryMessage>,
    artifacts: Vec<ArtifactHash>,
    redactions: Vec<RedactionRecord>,
    content_hash: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrajectoryMessage {
    #[allow(dead_code)]
    role: String,
    content: String,
    #[serde(with = "time::serde::rfc3339")]
    #[allow(dead_code)]
    timestamp: OffsetDateTime,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_tool_call_id"
    )]
    tool_call_id: Option<String>,
}

fn deserialize_tool_call_id<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    String::deserialize(deserializer).map(Some)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RedactionRecord {
    #[allow(dead_code)]
    rule: String,
    #[allow(dead_code)]
    count: u64,
}

pub(crate) fn load_artifacts(
    run: &Run,
    tasks: &[Task],
    sessions: &[AgentSession],
    artifact_root: &Path,
) -> DomainResult<(Vec<ArtifactHash>, ReviewRecord)> {
    if !matches!(
        run.state,
        RunState::Verifying | RunState::Completed | RunState::Failed
    ) {
        return Err(DomainError::new(
            ErrorCode::InvalidTransition,
            "evidence requires a pinned candidate in verifying or terminal state",
        ));
    }
    let candidate = run
        .candidate_revision
        .as_deref()
        .ok_or_else(|| DomainError::validation("evidence run has no candidate"))?;
    if tasks.is_empty() || tasks.iter().any(|task| task.state != TaskState::Succeeded) {
        return Err(DomainError::new(
            ErrorCode::PromotionGateFailed,
            "all execution tasks must succeed before final verification",
        ));
    }
    let root = artifact_root.canonicalize().map_err(|_| {
        DomainError::new(ErrorCode::NotFound, "artifact root cannot be canonicalized")
    })?;
    let mut trajectory_paths = Vec::new();
    for entry in fs::read_dir(&root)
        .map_err(|_| DomainError::new(ErrorCode::ExecutionFailed, "artifact root cannot be read"))?
    {
        let entry = entry.map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "artifact directory entry failed",
            )
        })?;
        let name = entry.file_name();
        let name = name.to_str().ok_or_else(|| {
            DomainError::new(ErrorCode::PolicyDenied, "artifact filename must be UTF-8")
        })?;
        if name.starts_with("trajectory-") && name.ends_with(".json") {
            trajectory_paths.push(name.to_owned());
        }
    }
    trajectory_paths.sort();
    if trajectory_paths.len() != tasks.len() {
        return Err(DomainError::new(
            ErrorCode::PromotionGateFailed,
            "trajectory count does not match the succeeded task graph",
        ));
    }

    let mut artifact_hashes = BTreeMap::<String, String>::new();
    let mut task_ids = BTreeSet::new();
    let mut trajectory_ids = BTreeSet::new();
    let mut reviewer_documents = Vec::new();
    for name in trajectory_paths {
        let bytes = read_artifact(&root, &name)?;
        insert_artifact(
            &mut artifact_hashes,
            name.clone(),
            encode_hex(&Sha256::digest(&bytes)),
        )?;
        let document: TrajectoryDocument = serde_json::from_slice(&bytes)
            .map_err(|_| DomainError::validation("trajectory does not match trajectory.v1"))?;
        validate_trajectory(&document, run, candidate)?;
        if !task_ids.insert(document.task_id.clone()) || !trajectory_ids.insert(document.id.clone())
        {
            return Err(DomainError::validation(
                "trajectory task and document IDs must be unique",
            ));
        }
        let task = tasks
            .iter()
            .find(|task| task.id == document.task_id)
            .ok_or_else(|| DomainError::validation("trajectory references an unknown task"))?;
        let session = sessions
            .iter()
            .find(|session| session.id == document.session_id)
            .ok_or_else(|| DomainError::validation("trajectory references an unknown session"))?;
        if session.task_id != task.id
            || session.generation != document.attempt
            || session.state != AgentSessionState::Completed
            || session.role != task.role
            || session.provider != document.provider
            || session.model != document.model
        {
            return Err(DomainError::new(
                ErrorCode::LeaseLost,
                "trajectory session is not the completed task generation",
            ));
        }
        for artifact in &document.artifacts {
            validate_relative_path(&artifact.path)?;
            let bytes = read_artifact(&root, &artifact.path)?;
            let actual = encode_hex(&Sha256::digest(&bytes));
            if actual != artifact.sha256 {
                return Err(DomainError::new(
                    ErrorCode::EvidenceImmutable,
                    "trajectory referenced artifact hash does not match its bytes",
                ));
            }
            insert_artifact(&mut artifact_hashes, artifact.path.clone(), actual)?;
        }
        if task.role == TaskRole::Reviewer {
            reviewer_documents.push((task, session, document));
        }
    }
    if task_ids.len() != tasks.len() {
        return Err(DomainError::validation(
            "one or more succeeded tasks have no canonical trajectory",
        ));
    }
    if !artifact_hashes.contains_key("patch.diff") {
        return Err(DomainError::validation(
            "candidate patch.diff is absent from trajectory evidence",
        ));
    }
    if reviewer_documents.len() != 1 {
        return Err(DomainError::new(
            ErrorCode::PromotionGateFailed,
            "exactly one distinct reviewer trajectory is mandatory",
        ));
    }
    let (reviewer_task, reviewer_session, reviewer) = reviewer_documents.remove(0);
    let reviews: Vec<&TrajectoryMessage> = reviewer
        .messages
        .iter()
        .filter(|message| message.tool_call_id.as_deref() == Some("review"))
        .collect();
    if reviews.len() != 1 {
        return Err(DomainError::validation(
            "reviewer trajectory must contain exactly one review tool result",
        ));
    }
    let (decision, summary) = reviews[0].content.split_once(": ").ok_or_else(|| {
        DomainError::validation("review tool result does not follow its canonical encoding")
    })?;
    if summary.trim().is_empty() {
        return Err(DomainError::validation("review summary is empty"));
    }
    let decision = match decision {
        "approved" => ReviewDecision::Approved,
        "changes_requested" => ReviewDecision::ChangesRequested,
        _ => return Err(DomainError::validation("unknown review decision")),
    };
    let review = ReviewRecord {
        id: format!("review-{}-{}", run.id, reviewer_session.id),
        task_id: reviewer_task.id.clone(),
        session_id: reviewer_session.id.clone(),
        generation: reviewer_session.generation,
        candidate_revision: candidate.to_owned(),
        decision,
        content_hash: String::new(),
    };
    let artifacts = artifact_hashes
        .into_iter()
        .map(|(path, sha256)| ArtifactHash { path, sha256 })
        .collect();
    Ok((artifacts, review))
}

pub(crate) fn read_artifact(root: &Path, relative: &str) -> DomainResult<Vec<u8>> {
    validate_relative_path(relative)?;
    let root = root.canonicalize().map_err(|_| {
        DomainError::new(ErrorCode::NotFound, "artifact root cannot be canonicalized")
    })?;
    let path = root.join(relative);
    let metadata = fs::symlink_metadata(&path).map_err(|_| {
        DomainError::new(ErrorCode::NotFound, "declared evidence artifact is missing")
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "evidence artifact must be a regular non-symlink file",
        ));
    }
    if metadata.len() > MAX_ARTIFACT_BYTES {
        return Err(DomainError::validation(
            "evidence artifact exceeds the 16 MiB replay limit",
        ));
    }
    let canonical = path.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::PolicyDenied,
            "artifact path cannot be canonicalized",
        )
    })?;
    if !canonical.starts_with(&root) {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "evidence artifact escapes its run root",
        ));
    }
    fs::read(canonical).map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "evidence artifact cannot be read",
        )
    })
}

fn validate_trajectory(
    document: &TrajectoryDocument,
    run: &Run,
    candidate: &str,
) -> DomainResult<()> {
    if document.schema_version != "1.0" {
        return Err(DomainError::new(
            ErrorCode::SchemaVersionUnsupported,
            "trajectory requires exact schema version 1.0",
        ));
    }
    if document.run_id != run.id {
        return Err(DomainError::validation("trajectory run identity drift"));
    }
    if document.candidate_revision != candidate {
        return Err(candidate_mismatch(
            "trajectory candidate does not match the pinned run candidate",
        ));
    }
    for value in [
        &document.id,
        &document.task_id,
        &document.session_id,
        &document.provider,
        &document.model,
    ] {
        if value.trim().is_empty() {
            return Err(DomainError::validation(
                "trajectory identity must be nonempty",
            ));
        }
    }
    if document.attempt == 0 || !matches!(document.harness.as_str(), "structured" | "freehand") {
        return Err(DomainError::validation(
            "trajectory attempt or harness is invalid",
        ));
    }
    if document.ended_at < document.started_at {
        return Err(DomainError::validation(
            "trajectory timestamps are reversed",
        ));
    }
    for message in &document.messages {
        if !matches!(
            message.role.as_str(),
            "system" | "user" | "assistant" | "tool"
        ) || message
            .tool_call_id
            .as_deref()
            .is_some_and(|identifier| identifier.trim().is_empty())
        {
            return Err(DomainError::validation(
                "trajectory message violates trajectory.v1",
            ));
        }
    }
    for redaction in &document.redactions {
        if redaction.rule.trim().is_empty() || redaction.count == 0 {
            return Err(DomainError::validation(
                "trajectory redaction metadata is invalid",
            ));
        }
    }
    for artifact in &document.artifacts {
        validate_hex(&artifact.sha256, 64, "trajectory.artifact.sha256")?;
    }
    validate_hex(&document.content_hash, 64, "trajectory.content_hash")?;
    let expected = canonical_hash(document, "content_hash")?;
    if expected != document.content_hash {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "trajectory content hash does not match its canonical content",
        ));
    }
    Ok(())
}

fn insert_artifact(
    artifacts: &mut BTreeMap<String, String>,
    path: String,
    sha256: String,
) -> DomainResult<()> {
    if let Some(existing) = artifacts.insert(path.clone(), sha256.clone())
        && existing != sha256
    {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            format!("artifact {path} has conflicting hashes"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::TrajectoryMessage;

    #[test]
    fn trajectory_message_rejects_explicit_null_tool_call_id() {
        let document = r#"{
            "role":"assistant",
            "content":"review",
            "timestamp":"2026-12-30T00:00:00Z",
            "tool_call_id":null
        }"#;
        assert!(serde_json::from_str::<TrajectoryMessage>(document).is_err());
    }
}
