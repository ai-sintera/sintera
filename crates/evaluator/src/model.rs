use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sintera_domain::{
    AgentSession, DomainError, DomainResult, ErrorCode, OffsetDateTime, Run, RunState, Task,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluatorIdentity {
    pub id: String,
    pub version: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Passed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckRecord {
    pub id: String,
    pub candidate_revision: String,
    pub status: CheckStatus,
    pub content_hash: String,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub finished_at: OffsetDateTime,
}

impl CheckRecord {
    pub fn new(
        id: impl Into<String>,
        candidate_revision: impl Into<String>,
        status: CheckStatus,
        started_at: OffsetDateTime,
        finished_at: OffsetDateTime,
    ) -> Self {
        Self {
            id: id.into(),
            candidate_revision: candidate_revision.into(),
            status,
            content_hash: String::new(),
            started_at,
            finished_at,
        }
    }

    pub fn normalize_hash(&mut self) -> DomainResult<()> {
        self.content_hash = canonical_hash(self, "content_hash")?;
        Ok(())
    }

    pub fn verify_hash(&self) -> DomainResult<()> {
        verify_supplied_hash(self, &self.content_hash, "content_hash")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecision {
    Approved,
    ChangesRequested,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewRecord {
    pub id: String,
    pub task_id: String,
    pub session_id: String,
    pub generation: u64,
    pub candidate_revision: String,
    pub decision: ReviewDecision,
    pub content_hash: String,
}

impl ReviewRecord {
    pub fn normalize_hash(&mut self) -> DomainResult<()> {
        self.content_hash = canonical_hash(self, "content_hash")?;
        Ok(())
    }

    pub fn verify_hash(&self) -> DomainResult<()> {
        verify_supplied_hash(self, &self.content_hash, "content_hash")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactHash {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryEvent {
    pub event_id: String,
    pub event_type: String,
    pub event_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceBundle {
    pub schema_version: String,
    pub id: String,
    pub run_id: String,
    pub base_revision: String,
    pub candidate_revision: String,
    pub terminal_state: RunState,
    pub evaluator: EvaluatorIdentity,
    pub checks: Vec<CheckRecord>,
    pub review: ReviewRecord,
    pub artifacts: Vec<ArtifactHash>,
    pub recovery_events: Vec<RecoveryEvent>,
    pub known_limitations: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub content_hash: String,
}

impl EvidenceBundle {
    pub fn verify_content_hash(&self) -> DomainResult<()> {
        verify_supplied_hash(self, &self.content_hash, "content_hash")
    }

    pub fn expected_terminal_state(&self) -> RunState {
        decision_for(&self.checks, &self.review)
    }

    pub fn validate_structure(&self) -> DomainResult<()> {
        if self.schema_version != "1.0" {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "evidence bundle requires exact schema version 1.0",
            ));
        }
        for value in [
            &self.id,
            &self.run_id,
            &self.evaluator.id,
            &self.evaluator.version,
        ] {
            if value.trim().is_empty() {
                return Err(DomainError::validation(
                    "evidence identities must be nonempty",
                ));
            }
        }
        validate_hex(&self.base_revision, 40, "base_revision")?;
        validate_hex(&self.candidate_revision, 40, "candidate_revision")?;
        validate_hex(&self.evaluator.content_hash, 64, "evaluator.content_hash")?;
        if !matches!(self.terminal_state, RunState::Completed | RunState::Failed) {
            return Err(DomainError::validation(
                "evidence terminal_state must be completed or failed",
            ));
        }
        if self.checks.is_empty() {
            return Err(DomainError::validation(
                "evidence requires at least one executed check",
            ));
        }
        let mut check_ids = BTreeSet::new();
        for check in &self.checks {
            if check.id.trim().is_empty() || !check_ids.insert(&check.id) {
                return Err(DomainError::validation(
                    "evidence check IDs must be nonempty and unique",
                ));
            }
            if check.candidate_revision != self.candidate_revision {
                return Err(candidate_mismatch(
                    "check candidate does not match the evidence",
                ));
            }
            if check.finished_at < check.started_at {
                return Err(DomainError::validation("check timestamps are reversed"));
            }
            check.verify_hash()?;
        }
        if self.review.candidate_revision != self.candidate_revision {
            return Err(candidate_mismatch(
                "review candidate does not match the evidence",
            ));
        }
        if self.review.generation == 0
            || self.review.id.trim().is_empty()
            || self.review.task_id.trim().is_empty()
            || self.review.session_id.trim().is_empty()
        {
            return Err(DomainError::validation("review identity is invalid"));
        }
        self.review.verify_hash()?;
        if self.artifacts.is_empty() {
            return Err(DomainError::validation(
                "evidence requires at least one artifact hash",
            ));
        }
        let mut artifact_paths = BTreeSet::new();
        for artifact in &self.artifacts {
            validate_relative_path(&artifact.path)?;
            validate_hex(&artifact.sha256, 64, "artifact.sha256")?;
            if !artifact_paths.insert(&artifact.path) {
                return Err(DomainError::validation(
                    "evidence artifact paths must be unique",
                ));
            }
        }
        let mut recovery_ids = BTreeSet::new();
        for event in &self.recovery_events {
            if event.event_id.trim().is_empty() || !recovery_ids.insert(&event.event_id) {
                return Err(DomainError::validation(
                    "recovery event IDs must be nonempty and unique",
                ));
            }
            validate_hex(&event.event_hash, 64, "recovery_event.event_hash")?;
        }
        if self
            .known_limitations
            .iter()
            .any(|item| item.trim().is_empty())
        {
            return Err(DomainError::validation(
                "known limitations must be nonempty",
            ));
        }
        self.verify_content_hash()?;
        if self.expected_terminal_state() != self.terminal_state {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "evidence terminal state does not follow its checks and review",
            ));
        }
        Ok(())
    }

    pub fn equivalent_to(&self, other: &Self) -> bool {
        let checks_equivalent = self.checks.len() == other.checks.len()
            && self.checks.iter().zip(&other.checks).all(|(left, right)| {
                left.id == right.id
                    && left.candidate_revision == right.candidate_revision
                    && left.status == right.status
            });
        self.id == other.id
            && self.run_id == other.run_id
            && self.base_revision == other.base_revision
            && self.candidate_revision == other.candidate_revision
            && self.terminal_state == other.terminal_state
            && self.evaluator == other.evaluator
            && checks_equivalent
            && self.review.id == other.review.id
            && self.review.task_id == other.review.task_id
            && self.review.session_id == other.review.session_id
            && self.review.generation == other.review.generation
            && self.review.candidate_revision == other.review.candidate_revision
            && self.review.decision == other.review.decision
            && self.artifacts == other.artifacts
            && self.recovery_events == other.recovery_events
            && self.known_limitations == other.known_limitations
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluationReport {
    pub evaluator: EvaluatorIdentity,
    pub checks: Vec<CheckRecord>,
    pub review: ReviewRecord,
    pub artifacts: Vec<ArtifactHash>,
    pub recovery_events: Vec<RecoveryEvent>,
}

impl EvaluationReport {
    pub fn terminal_state(&self) -> RunState {
        decision_for(&self.checks, &self.review)
    }

    pub fn normalized(mut self) -> DomainResult<Self> {
        if self.checks.is_empty() {
            return Err(DomainError::new(
                ErrorCode::PromotionGateFailed,
                "at least one deterministic check is mandatory",
            ));
        }
        for check in &mut self.checks {
            check.normalize_hash()?;
        }
        self.review.normalize_hash()?;
        Ok(self)
    }
}

#[derive(Debug, Clone)]
pub struct VerificationRequest {
    pub run: Run,
    pub tasks: Vec<Task>,
    pub sessions: Vec<AgentSession>,
    pub artifact_root: PathBuf,
    pub worktree_path: PathBuf,
    pub evaluated_at: OffsetDateTime,
}

fn decision_for(checks: &[CheckRecord], review: &ReviewRecord) -> RunState {
    if checks
        .iter()
        .all(|check| check.status == CheckStatus::Passed)
        && review.decision == ReviewDecision::Approved
    {
        RunState::Completed
    } else {
        RunState::Failed
    }
}

pub(crate) fn canonical_hash<T: Serialize>(value: &T, hash_field: &str) -> DomainResult<String> {
    let mut value = serde_json::to_value(value)
        .map_err(|_| DomainError::validation("value cannot be converted to canonical JSON"))?;
    value
        .as_object_mut()
        .and_then(|object| object.remove(hash_field))
        .ok_or_else(|| DomainError::validation("canonical hash field is missing"))?;
    let bytes = serde_json::to_vec(&value)
        .map_err(|_| DomainError::validation("canonical JSON serialization failed"))?;
    Ok(encode_hex(&Sha256::digest(bytes)))
}

pub(crate) fn verify_supplied_hash<T: Serialize>(
    value: &T,
    supplied: &str,
    hash_field: &str,
) -> DomainResult<()> {
    let expected = canonical_hash(value, hash_field)?;
    if expected != supplied {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "record content hash does not match its canonical content",
        ));
    }
    Ok(())
}

pub(crate) fn validate_hex(value: &str, length: usize, field: &str) -> DomainResult<()> {
    if value.len() != length
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(DomainError::validation(format!(
            "{field} must contain {length} lowercase hexadecimal characters"
        )));
    }
    Ok(())
}

pub(crate) fn validate_relative_path(value: &str) -> DomainResult<()> {
    let path = std::path::Path::new(value);
    if value.is_empty()
        || path.is_absolute()
        || path.components().any(|component| {
            !matches!(component, std::path::Component::Normal(_))
                || component
                    .as_os_str()
                    .to_str()
                    .is_none_or(|part| part.eq_ignore_ascii_case(".git") || part == "..")
        })
    {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "evidence artifact path must remain a relative non-Git path",
        ));
    }
    Ok(())
}

pub(crate) fn candidate_mismatch(message: impl Into<String>) -> DomainError {
    DomainError::new(ErrorCode::CandidateRevisionMismatch, message)
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::EvaluatorIdentity;

    #[test]
    fn evaluator_identity_rejects_unknown_fields() {
        let document = serde_json::json!({
            "id": "fixture-checks",
            "version": "1.0.0",
            "content_hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "unexpected": "must-fail"
        });
        assert!(serde_json::from_value::<EvaluatorIdentity>(document).is_err());
    }
}
