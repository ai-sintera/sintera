//! Independent candidate checks, immutable evidence bundles, and verified replay.

mod artifacts;
mod fixture_check;
mod model;
mod real;
mod skill;
mod trusted;

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sintera_domain::{DomainError, DomainResult, ErrorCode, Event, Run, RunState};
use sintera_storage::{StorageError, Store};

pub use model::{
    ArtifactHash, CheckRecord, CheckStatus, EvaluationReport, EvaluatorIdentity, EvidenceBundle,
    RecoveryEvent, ReviewDecision, ReviewRecord, VerificationRequest,
};
pub use real::{
    CandidateRecordV2, CandidateVerificationState, CheckReferenceV2, CheckStatusV2,
    EvidenceBundleV2, EvidenceUsageStatus, EvidenceUsageV2, PartialEvidenceRequest,
    RepairDecisionReferenceV2, ReviewRecordV2, TrajectoryReferenceV2, prepare_partial_evidence,
};
pub use skill::{SkillEvaluationRequest, evaluate_skill};
pub use trusted::{
    CommandIdentity, DiagnosticSanitizer, EvaluatorCheckKind, EvaluatorResult, EvaluatorSourceHash,
    ProjectKind, RealEvaluationReport, RealVerificationEngine, RealVerificationRequest,
    TrustedEvaluator, TrustedEvaluatorCheck, TrustedEvaluatorPack, prepare_real_evidence,
    verify_real_evidence,
};

use artifacts::{load_artifacts, read_artifact};
use model::{candidate_mismatch, canonical_hash, validate_hex};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluatorPack {
    pub schema_version: String,
    pub id: String,
    pub version: String,
    pub content_hash: String,
    pub command: Vec<String>,
    pub timeout_seconds: u64,
    pub capabilities: Vec<String>,
    pub input_schema: String,
    pub output_schema: String,
    pub evidence_files: Vec<String>,
}

pub trait VerificationEngine {
    fn evaluate(
        &self,
        store: &Store,
        request: &VerificationRequest,
    ) -> DomainResult<EvaluationReport>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct IndependentEvaluator;

impl VerificationEngine for IndependentEvaluator {
    fn evaluate(
        &self,
        store: &Store,
        request: &VerificationRequest,
    ) -> DomainResult<EvaluationReport> {
        let pack = fixture_evaluator_pack()?;
        validate_fixture_run_identity(&request.run, &pack)?;
        validate_request_paths(request, true)?;
        let (artifacts, review) = load_artifacts(
            &request.run,
            &request.tasks,
            &request.sessions,
            &request.artifact_root,
        )?;
        let checks = fixture_check::run(
            &request.run,
            &request.worktree_path,
            Duration::from_secs(pack.timeout_seconds),
            request.evaluated_at,
        )?;
        let events = store.events(&request.run.id).map_err(map_storage)?;
        Ok(EvaluationReport {
            evaluator: EvaluatorIdentity {
                id: pack.id,
                version: pack.version,
                content_hash: pack.content_hash,
            },
            checks,
            review,
            artifacts,
            recovery_events: recovery_references(&events, None),
        })
    }
}

pub fn fixture_evaluator_pack() -> DomainResult<EvaluatorPack> {
    let pack: EvaluatorPack = serde_json::from_str(include_str!("fixture_pack.json"))
        .map_err(|_| DomainError::validation("fixture evaluator pack is invalid JSON"))?;
    if pack.schema_version != "1.0"
        || pack.id != "fixture-checks"
        || pack.command != ["internal:fixture-candidate-v1"]
        || pack.timeout_seconds == 0
        || !pack.capabilities.iter().any(|item| item == "linux")
        || !pack.capabilities.iter().any(|item| item == "git")
        || pack.input_schema != "run.v1"
        || pack.output_schema != "evidence-bundle.v1"
        || pack.evidence_files != ["evidence.json"]
    {
        return Err(DomainError::new(
            ErrorCode::ContractValidationFailed,
            "fixture evaluator pack does not match its allowlisted contract",
        ));
    }
    validate_hex(&pack.content_hash, 64, "evaluator_pack.content_hash")?;
    let mut value = serde_json::to_value(&pack)
        .map_err(|_| DomainError::validation("evaluator pack cannot be canonicalized"))?;
    value
        .as_object_mut()
        .and_then(|object| object.remove("content_hash"))
        .ok_or_else(|| DomainError::validation("evaluator pack content_hash is missing"))?;
    let canonical = serde_json::to_vec(&value)
        .map_err(|_| DomainError::validation("evaluator pack cannot be serialized"))?;
    let mut hash = Sha256::new();
    hash.update(canonical);
    hash.update([0]);
    hash.update(include_bytes!("fixture_check.rs"));
    let expected = model::encode_hex(&hash.finalize());
    if expected != pack.content_hash {
        return Err(DomainError::new(
            ErrorCode::ContractValidationFailed,
            "fixture evaluator pack hash does not cover its manifest and implementation",
        ));
    }
    Ok(pack)
}

pub fn prepare_evidence(
    report: &EvaluationReport,
    request: &VerificationRequest,
    terminal_state: RunState,
) -> DomainResult<EvidenceBundle> {
    validate_request_paths(request, false)?;
    if !matches!(terminal_state, RunState::Completed | RunState::Failed) {
        return Err(DomainError::validation(
            "evidence preparation requires completed or failed terminal state",
        ));
    }
    let pack = fixture_evaluator_pack()?;
    validate_fixture_run_identity(&request.run, &pack)?;
    let report = report.clone().normalized()?;
    if report.evaluator.id != pack.id
        || report.evaluator.version != pack.version
        || report.evaluator.content_hash != pack.content_hash
    {
        return Err(DomainError::new(
            ErrorCode::ContractValidationFailed,
            "verification report evaluator identity or hash is not current",
        ));
    }
    let candidate = request
        .run
        .candidate_revision
        .as_deref()
        .ok_or_else(|| DomainError::validation("evidence requires a pinned candidate"))?;
    if report
        .checks
        .iter()
        .any(|check| check.candidate_revision != candidate)
    {
        return Err(candidate_mismatch(
            "check result belongs to another candidate",
        ));
    }
    if report.review.candidate_revision != candidate {
        return Err(candidate_mismatch(
            "review result belongs to another candidate",
        ));
    }
    if report.terminal_state() != terminal_state {
        return Err(DomainError::new(
            ErrorCode::PromotionGateFailed,
            "terminal decision does not follow the recorded gates",
        ));
    }
    let mut evidence = EvidenceBundle {
        schema_version: "1.0".to_owned(),
        id: format!("evidence-{}", request.run.id),
        run_id: request.run.id.clone(),
        base_revision: request.run.base_revision.clone(),
        candidate_revision: candidate.to_owned(),
        terminal_state,
        evaluator: report.evaluator,
        checks: report.checks,
        review: report.review,
        artifacts: report.artifacts,
        recovery_events: report.recovery_events,
        known_limitations: vec![
            "T030 deterministic fixture checks only; no third-party evaluator packs".to_owned(),
        ],
        created_at: request.evaluated_at,
        content_hash: String::new(),
    };
    evidence.content_hash = canonical_hash(&evidence, "content_hash")?;
    evidence.validate_structure()?;
    let root = request.artifact_root.canonicalize().map_err(|_| {
        DomainError::new(ErrorCode::NotFound, "artifact root cannot be canonicalized")
    })?;
    let path = root.join("evidence.json");
    if path.exists() || fs::symlink_metadata(&path).is_ok() {
        return reuse_prepared(&root, &evidence);
    }
    let bytes = serde_json::to_vec_pretty(&evidence)
        .map_err(|_| DomainError::validation("evidence bundle cannot be serialized"))?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = match options.open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return reuse_prepared(&root, &evidence);
        }
        Err(_) => {
            return Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "immutable evidence file cannot be created",
            ));
        }
    };
    std::io::Write::write_all(&mut file, &bytes).map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "evidence write did not complete",
        )
    })?;
    file.sync_all().map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "evidence file could not be synchronized",
        )
    })?;
    let mut permissions = file
        .metadata()
        .map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "evidence metadata is unavailable",
            )
        })?
        .permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(0o400);
    }
    #[cfg(not(unix))]
    {
        permissions.set_readonly(true);
    }
    fs::set_permissions(&path, permissions).map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "evidence read-only permissions could not be set",
        )
    })?;
    fs::File::open(&root)
        .and_then(|directory| directory.sync_all())
        .map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "evidence directory could not be synchronized",
            )
        })?;
    Ok(evidence)
}

pub fn replay(store: &Store, run_id: &str, artifact_root: &Path) -> DomainResult<EvidenceBundle> {
    let events = store.events(run_id).map_err(map_storage)?;
    let snapshot = store.replay_run(run_id).map_err(map_storage)?;
    let run = snapshot
        .run
        .clone()
        .ok_or_else(|| DomainError::new(ErrorCode::NotFound, "evidence run is missing"))?;
    let terminal: Vec<&Event> = events
        .iter()
        .filter(|event| {
            matches!(
                event.event_type.as_str(),
                "verification.completed" | "verification.failed"
            )
        })
        .collect();
    if terminal.len() != 1 {
        return Err(DomainError::new(
            ErrorCode::InvalidTransition,
            "evidence replay requires exactly one terminal verification event",
        ));
    }
    let terminal = terminal[0];
    let expected_event = match run.state {
        RunState::Completed => "verification.completed",
        RunState::Failed => "verification.failed",
        _ => {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "terminal evidence event does not match the Run projection",
            ));
        }
    };
    if terminal.event_type != expected_event
        || terminal.candidate_revision != run.candidate_revision
        || terminal.base_revision != run.base_revision
    {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "terminal evidence event identity does not match the Run",
        ));
    }
    let root = validated_artifact_root(&run, artifact_root)?;
    let bytes = read_artifact(&root, "evidence.json")?;
    let evidence: EvidenceBundle = serde_json::from_slice(&bytes).map_err(|_| {
        DomainError::new(
            ErrorCode::EvidenceImmutable,
            "evidence file is not evidence-bundle.v1",
        )
    })?;
    let embedded: EvidenceBundle =
        serde_json::from_value(terminal.data.get("evidence").cloned().ok_or_else(|| {
            DomainError::new(
                ErrorCode::EvidenceImmutable,
                "terminal event has no evidence bundle",
            )
        })?)
        .map_err(|_| {
            DomainError::new(
                ErrorCode::EvidenceImmutable,
                "terminal event evidence is invalid",
            )
        })?;
    if evidence != embedded {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "evidence file differs from the terminal event bundle",
        ));
    }
    evidence.validate_structure()?;
    let pack = fixture_evaluator_pack()?;
    validate_fixture_run_identity(&run, &pack)?;
    if evidence.evaluator.id != pack.id
        || evidence.evaluator.version != pack.version
        || evidence.evaluator.content_hash != pack.content_hash
    {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "evidence evaluator identity or pack hash is not current",
        ));
    }
    if evidence.run_id != run.id
        || evidence.base_revision != run.base_revision
        || evidence.candidate_revision != run.candidate_revision.clone().unwrap_or_default()
        || evidence.terminal_state != run.state
    {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "evidence run, revision, or terminal state does not match replay",
        ));
    }
    let (artifacts, mut review) = load_artifacts(&run, &snapshot.tasks, &snapshot.sessions, &root)?;
    review.normalize_hash()?;
    if evidence.artifacts != artifacts || evidence.review != review {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "evidence artifacts or review do not match persisted trajectories",
        ));
    }
    let expected_recovery = recovery_references(&events, Some(terminal.sequence));
    if evidence.recovery_events != expected_recovery {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "evidence recovery references do not match the verified event chain",
        ));
    }
    Ok(evidence)
}

fn reuse_prepared(root: &Path, expected: &EvidenceBundle) -> DomainResult<EvidenceBundle> {
    let bytes = read_artifact(root, "evidence.json")?;
    let existing: EvidenceBundle = serde_json::from_slice(&bytes).map_err(|_| {
        DomainError::new(
            ErrorCode::EvidenceImmutable,
            "existing evidence bundle is malformed",
        )
    })?;
    existing.validate_structure()?;
    if !existing.equivalent_to(expected) {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "existing evidence bundle cannot be replaced by a different result",
        ));
    }
    Ok(existing)
}

fn validate_fixture_run_identity(run: &Run, pack: &EvaluatorPack) -> DomainResult<()> {
    let expected = format!("{}@{}+{}", pack.id, pack.version, &pack.content_hash[..16]);
    if run.evaluator_version_id.as_deref() != Some(expected.as_str()) {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "fixture evaluator requires an explicitly selected deterministic fixture run",
        ));
    }
    Ok(())
}

fn recovery_references(events: &[Event], through_sequence: Option<u64>) -> Vec<RecoveryEvent> {
    events
        .iter()
        .filter(|event| through_sequence.is_none_or(|sequence| event.sequence <= sequence))
        .filter(|event| {
            event.event_type.starts_with("recovery.") || event.event_type == "result.late_rejected"
        })
        .map(|event| RecoveryEvent {
            event_id: event.event_id.clone(),
            event_type: event.event_type.clone(),
            event_hash: event.event_hash.clone(),
        })
        .collect()
}

fn validate_request_paths(
    request: &VerificationRequest,
    include_worktree: bool,
) -> DomainResult<PathBuf> {
    let root = validated_artifact_root(&request.run, &request.artifact_root)?;
    if include_worktree {
        let repository = canonical_directory(Path::new(&request.run.repository_path))?;
        let worktree = canonical_directory(&request.worktree_path)?;
        let expected =
            canonical_directory(&repository.join(".sintera/worktrees").join(&request.run.id))?;
        let recorded =
            canonical_directory(Path::new(request.run.worktree_path.as_deref().ok_or_else(
                || DomainError::validation("verification run has no worktree"),
            )?))?;
        if worktree != expected || recorded != expected {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "verification worktree is not the run's canonical assigned worktree",
            ));
        }
    }
    Ok(root)
}

fn validated_artifact_root(run: &Run, artifact_root: &Path) -> DomainResult<PathBuf> {
    let repository = canonical_directory(Path::new(&run.repository_path))?;
    let actual = canonical_directory(artifact_root)?;
    let expected = canonical_directory(&repository.join(".sintera/artifacts").join(&run.id))?;
    if actual != expected {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "evidence root is not the run's canonical artifact directory",
        ));
    }
    Ok(actual)
}

fn canonical_directory(path: &Path) -> DomainResult<PathBuf> {
    let canonical = path.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "required verification directory is missing",
        )
    })?;
    if !canonical.is_dir() {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "verification path must be a real directory",
        ));
    }
    Ok(canonical)
}

fn map_storage(error: StorageError) -> DomainError {
    match error {
        StorageError::Domain(error) => error,
        other => DomainError::new(ErrorCode::ExecutionFailed, other.to_string()),
    }
}
