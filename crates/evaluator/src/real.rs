use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::path::PathBuf;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use serde::{Deserialize, Serialize};
use sintera_domain::{DomainError, DomainResult, ErrorCode, OffsetDateTime, Run, RunState};

use crate::model::{
    ArtifactHash, RecoveryEvent, ReviewDecision, canonical_hash, validate_hex,
    validate_relative_path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateVerificationState {
    Proposed,
    Verifying,
    Verified,
    Rejected,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandidateRecordV2 {
    pub candidate_revision: String,
    pub parent_revision: Option<String>,
    pub repair_sequence: u64,
    pub verification_state: CandidateVerificationState,
    pub candidate_evidence_hash: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatusV2 {
    Passed,
    Failed,
    Denied,
    Timeout,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckReferenceV2 {
    pub check_id: String,
    pub candidate_revision: String,
    pub evaluator_result_hash: String,
    pub status: CheckStatusV2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewRecordV2 {
    pub review_id: String,
    pub candidate_revision: String,
    pub reviewer_session_id: String,
    pub decision: ReviewDecision,
    pub review_hash: String,
}

impl ReviewRecordV2 {
    pub fn seal(mut self) -> DomainResult<Self> {
        self.review_hash = canonical_hash(&self, "review_hash")?;
        self.verify_hash()?;
        Ok(self)
    }

    pub fn verify_hash(&self) -> DomainResult<()> {
        validate_hex(&self.review_hash, 64, "review_hash")?;
        if canonical_hash(self, "review_hash")? != self.review_hash {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "review v2 hash does not match its canonical content",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepairDecisionReferenceV2 {
    pub decision_id: String,
    pub parent_candidate: String,
    pub decision_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrajectoryReferenceV2 {
    pub id: String,
    pub candidate_revision: Option<String>,
    pub content_hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceUsageStatus {
    Complete,
    Partial,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceUsageV2 {
    pub status: EvidenceUsageStatus,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cost_micro_usd: Option<u64>,
    pub currency: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceBundleV2 {
    pub schema_version: String,
    pub id: String,
    pub run_id: String,
    pub base_revision: String,
    pub current_candidate: Option<String>,
    pub terminal_state: RunState,
    pub configuration_hash: String,
    pub provider_profile_hash: String,
    pub policy_hash: String,
    pub disclosure_grant_hash: String,
    pub candidates: Vec<CandidateRecordV2>,
    pub checks: Vec<CheckReferenceV2>,
    pub reviews: Vec<ReviewRecordV2>,
    pub repair_decisions: Vec<RepairDecisionReferenceV2>,
    pub trajectories: Vec<TrajectoryReferenceV2>,
    pub model_usage: EvidenceUsageV2,
    pub recovery_events: Vec<RecoveryEvent>,
    pub artifacts: Vec<ArtifactHash>,
    pub known_limitations: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub content_hash: String,
}

impl EvidenceBundleV2 {
    pub fn seal(mut self) -> DomainResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate_structure()?;
        Ok(self)
    }

    pub fn verify_content_hash(&self) -> DomainResult<()> {
        validate_hex(&self.content_hash, 64, "content_hash")?;
        if canonical_hash(self, "content_hash")? != self.content_hash {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "evidence v2 content hash does not match canonical content",
            ));
        }
        Ok(())
    }

    pub fn validate_structure(&self) -> DomainResult<()> {
        if self.schema_version != "2.0" {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "evidence v2 requires exact schema version 2.0",
            ));
        }
        if self.id.trim().is_empty()
            || self.run_id.trim().is_empty()
            || !matches!(
                self.terminal_state,
                RunState::Completed | RunState::Failed | RunState::Cancelled
            )
        {
            return Err(DomainError::validation(
                "evidence v2 identity or terminal state is invalid",
            ));
        }
        validate_hex(&self.base_revision, 40, "base_revision")?;
        if let Some(candidate) = &self.current_candidate {
            validate_hex(candidate, 40, "current_candidate")?;
        }
        for (field, value) in [
            ("configuration_hash", &self.configuration_hash),
            ("provider_profile_hash", &self.provider_profile_hash),
            ("policy_hash", &self.policy_hash),
            ("disclosure_grant_hash", &self.disclosure_grant_hash),
        ] {
            validate_hex(value, 64, field)?;
        }
        let mut candidates = BTreeSet::new();
        for candidate in &self.candidates {
            validate_hex(&candidate.candidate_revision, 40, "candidate_revision")?;
            if let Some(parent) = &candidate.parent_revision {
                validate_hex(parent, 40, "parent_revision")?;
            }
            if let Some(hash) = &candidate.candidate_evidence_hash {
                validate_hex(hash, 64, "candidate_evidence_hash")?;
            }
            if !candidates.insert(&candidate.candidate_revision) {
                return Err(DomainError::validation(
                    "evidence v2 candidate identities must be unique",
                ));
            }
        }
        if self
            .current_candidate
            .as_ref()
            .is_some_and(|candidate| !candidates.is_empty() && !candidates.contains(candidate))
        {
            return Err(DomainError::new(
                ErrorCode::CandidateRevisionMismatch,
                "evidence v2 current candidate is absent from candidate records",
            ));
        }
        for check in &self.checks {
            validate_hex(&check.candidate_revision, 40, "check candidate_revision")?;
            validate_hex(&check.evaluator_result_hash, 64, "evaluator_result_hash")?;
            if check.check_id.trim().is_empty()
                || (!candidates.is_empty() && !candidates.contains(&check.candidate_revision))
            {
                return Err(DomainError::new(
                    ErrorCode::CandidateRevisionMismatch,
                    "evidence v2 check identity or candidate is invalid",
                ));
            }
        }
        for review in &self.reviews {
            validate_hex(&review.candidate_revision, 40, "review candidate_revision")?;
            if review.review_id.trim().is_empty()
                || review.reviewer_session_id.trim().is_empty()
                || (!candidates.is_empty() && !candidates.contains(&review.candidate_revision))
            {
                return Err(DomainError::new(
                    ErrorCode::CandidateRevisionMismatch,
                    "evidence v2 review identity or candidate is invalid",
                ));
            }
            review.verify_hash()?;
        }
        for repair in &self.repair_decisions {
            validate_hex(&repair.parent_candidate, 40, "parent_candidate")?;
            validate_hex(&repair.decision_hash, 64, "decision_hash")?;
            if repair.decision_id.trim().is_empty() {
                return Err(DomainError::validation("repair decision identity is empty"));
            }
        }
        let mut trajectory_ids = BTreeSet::new();
        for trajectory in &self.trajectories {
            if trajectory.id.trim().is_empty() || !trajectory_ids.insert(&trajectory.id) {
                return Err(DomainError::validation(
                    "evidence v2 trajectory identities must be nonempty and unique",
                ));
            }
            if let Some(candidate) = &trajectory.candidate_revision {
                validate_hex(candidate, 40, "trajectory candidate_revision")?;
            }
            validate_hex(&trajectory.content_hash, 64, "trajectory content_hash")?;
        }
        match self.model_usage.status {
            EvidenceUsageStatus::Complete
                if self.model_usage.input_tokens.is_none()
                    || self.model_usage.output_tokens.is_none() =>
            {
                return Err(DomainError::validation(
                    "complete evidence v2 usage requires token counts",
                ));
            }
            EvidenceUsageStatus::Unknown
                if self.model_usage.input_tokens.is_some()
                    || self.model_usage.output_tokens.is_some() =>
            {
                return Err(DomainError::validation(
                    "unknown evidence v2 usage cannot report token counts",
                ));
            }
            _ => {}
        }
        if self
            .model_usage
            .currency
            .as_deref()
            .is_some_and(|currency| currency != "USD")
        {
            return Err(DomainError::validation(
                "evidence v2 usage currency must be USD",
            ));
        }
        for artifact in &self.artifacts {
            validate_relative_path(&artifact.path)?;
            validate_hex(&artifact.sha256, 64, "artifact sha256")?;
        }
        for event in &self.recovery_events {
            if event.event_id.trim().is_empty() || event.event_type.trim().is_empty() {
                return Err(DomainError::validation("recovery event identity is empty"));
            }
            validate_hex(&event.event_hash, 64, "recovery event hash")?;
        }
        if self
            .known_limitations
            .iter()
            .any(|limitation| limitation.trim().is_empty())
        {
            return Err(DomainError::validation(
                "evidence v2 known limitations must be nonempty",
            ));
        }
        if self.terminal_state == RunState::Completed {
            let candidate = self.current_candidate.as_ref().ok_or_else(|| {
                DomainError::validation("completed evidence v2 requires a current candidate")
            })?;
            if self.checks.is_empty()
                || self.checks.iter().any(|check| {
                    check.status != CheckStatusV2::Passed || &check.candidate_revision != candidate
                })
                || !self.reviews.iter().any(|review| {
                    review.decision == ReviewDecision::Approved
                        && &review.candidate_revision == candidate
                })
                || !self.candidates.iter().any(|record| {
                    &record.candidate_revision == candidate
                        && record.verification_state == CandidateVerificationState::Verified
                })
            {
                return Err(DomainError::new(
                    ErrorCode::PromotionGateFailed,
                    "completed evidence v2 lacks current passed checks, approved review, or verified candidate",
                ));
            }
        }
        self.verify_content_hash()
    }
}

#[derive(Debug, Clone)]
pub struct PartialEvidenceRequest {
    pub run: Run,
    pub artifact_root: PathBuf,
    pub configuration_hash: String,
    pub provider_profile_hash: String,
    pub policy_hash: String,
    pub disclosure_grant_hash: String,
    pub candidates: Vec<CandidateRecordV2>,
    pub reviews: Vec<ReviewRecordV2>,
    pub trajectories: Vec<TrajectoryReferenceV2>,
    pub model_usage: EvidenceUsageV2,
    pub artifacts: Vec<ArtifactHash>,
    pub known_limitations: Vec<String>,
    pub created_at: OffsetDateTime,
}

/// Write failed/cancelled execution evidence without making a verification or promotion decision.
pub fn prepare_partial_evidence(request: PartialEvidenceRequest) -> DomainResult<EvidenceBundleV2> {
    if !matches!(request.run.state, RunState::Failed | RunState::Cancelled) {
        return Err(DomainError::new(
            ErrorCode::InvalidTransition,
            "partial execution evidence requires a failed or cancelled run",
        ));
    }
    let root = crate::validated_artifact_root(&request.run, &request.artifact_root)?;
    let evidence = EvidenceBundleV2 {
        schema_version: "2.0".into(),
        id: format!("evidence-{}", request.run.id),
        run_id: request.run.id.clone(),
        base_revision: request.run.base_revision.clone(),
        current_candidate: request.run.candidate_revision.clone(),
        terminal_state: request.run.state,
        configuration_hash: request.configuration_hash,
        provider_profile_hash: request.provider_profile_hash,
        policy_hash: request.policy_hash,
        disclosure_grant_hash: request.disclosure_grant_hash,
        candidates: request.candidates,
        checks: Vec::new(),
        reviews: request.reviews,
        repair_decisions: Vec::new(),
        trajectories: request.trajectories,
        model_usage: request.model_usage,
        recovery_events: Vec::new(),
        artifacts: request.artifacts,
        known_limitations: request.known_limitations,
        created_at: request.created_at,
        content_hash: String::new(),
    }
    .seal()?;
    let bytes = serde_json::to_vec_pretty(&evidence)
        .map_err(|_| DomainError::validation("partial evidence v2 cannot be serialized"))?;
    let path = root.join("partial-evidence.json");
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&path).map_err(|_| {
        DomainError::new(
            ErrorCode::EvidenceImmutable,
            "partial evidence already exists or cannot be created safely",
        )
    })?;
    std::io::Write::write_all(&mut file, &bytes).map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "partial evidence write did not complete",
        )
    })?;
    file.sync_all().map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "partial evidence could not be synchronized",
        )
    })?;
    let mut permissions = file
        .metadata()
        .map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "partial evidence metadata is unavailable",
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
            "partial evidence read-only permissions could not be set",
        )
    })?;
    fs::File::open(&root)
        .and_then(|directory| directory.sync_all())
        .map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "partial evidence directory could not be synchronized",
            )
        })?;
    Ok(evidence)
}
