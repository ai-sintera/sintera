use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use crate::error::{DomainError, DomainResult, ErrorCode, require_lowercase_hex, require_nonempty};
use crate::model::SCHEMA_VERSION;

const MAX_SKILL_CONTENT_BYTES: usize = 1024 * 1024;
const MAX_BENCHMARK_CASES: usize = 4096;
const MAX_CASE_TEXT_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub schema_version: String,
    pub id: String,
    pub name: String,
    pub current_version_id: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl Skill {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        current_version_id: impl Into<String>,
        created_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let skill = Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            id: id.into(),
            name: name.into(),
            current_version_id: current_version_id.into(),
            created_at,
        };
        skill.validate()?;
        Ok(skill)
    }

    pub fn validate(&self) -> DomainResult<()> {
        validate_schema(&self.schema_version, "Skill")?;
        require_nonempty(&self.id, "Skill.id")?;
        require_nonempty(&self.name, "Skill.name")?;
        require_nonempty(&self.current_version_id, "Skill.current_version_id")?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillVersionStatus {
    Candidate,
    Accepted,
    Rejected,
    Superseded,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillVersion {
    pub schema_version: String,
    pub skill_id: String,
    pub version_id: String,
    pub version: String,
    pub content: String,
    pub content_hash: String,
    #[serde(deserialize_with = "required_option")]
    pub parent_version_id: Option<String>,
    pub status: SkillVersionStatus,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillManifest {
    pub schema_version: String,
    pub skill_id: String,
    pub version_id: String,
    pub version: String,
    pub content_hash: String,
    #[serde(deserialize_with = "required_option")]
    pub parent_version_id: Option<String>,
    pub status: SkillVersionStatus,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl SkillVersion {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        skill_id: impl Into<String>,
        version_id: impl Into<String>,
        version: impl Into<String>,
        content: impl Into<String>,
        parent_version_id: Option<String>,
        status: SkillVersionStatus,
        created_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let content = content.into();
        let content_hash = sha256(content.as_bytes());
        let version = Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            skill_id: skill_id.into(),
            version_id: version_id.into(),
            version: version.into(),
            content,
            content_hash,
            parent_version_id,
            status,
            created_at,
        };
        version.validate()?;
        Ok(version)
    }

    pub fn manifest(&self) -> SkillManifest {
        SkillManifest {
            schema_version: self.schema_version.clone(),
            skill_id: self.skill_id.clone(),
            version_id: self.version_id.clone(),
            version: self.version.clone(),
            content_hash: self.content_hash.clone(),
            parent_version_id: self.parent_version_id.clone(),
            status: self.status,
            created_at: self.created_at,
        }
    }

    pub fn validate(&self) -> DomainResult<()> {
        validate_schema(&self.schema_version, "SkillVersion")?;
        require_nonempty(&self.skill_id, "SkillVersion.skill_id")?;
        require_nonempty(&self.version_id, "SkillVersion.version_id")?;
        validate_version_label(&self.version)?;
        if self.content.len() > MAX_SKILL_CONTENT_BYTES {
            return Err(DomainError::validation(
                "SkillVersion.content exceeds its 1 MiB limit",
            ));
        }
        require_lowercase_hex(&self.content_hash, 64, "SkillVersion.content_hash")?;
        if self.content_hash != sha256(self.content.as_bytes()) {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "SkillVersion.content_hash does not match exact content bytes",
            ));
        }
        if let Some(parent) = &self.parent_version_id {
            require_nonempty(parent, "SkillVersion.parent_version_id")?;
        }
        if self.status == SkillVersionStatus::Candidate && self.parent_version_id.is_none() {
            return Err(DomainError::validation(
                "candidate SkillVersion.parent_version_id is required",
            ));
        }
        Ok(())
    }

    pub fn transition_to(&mut self, next: SkillVersionStatus) -> DomainResult<()> {
        let allowed = matches!(
            (self.status, next),
            (
                SkillVersionStatus::Candidate,
                SkillVersionStatus::Accepted | SkillVersionStatus::Rejected
            ) | (SkillVersionStatus::Accepted, SkillVersionStatus::Superseded)
                | (SkillVersionStatus::Superseded, SkillVersionStatus::Accepted)
        );
        if !allowed {
            return Err(DomainError::new(
                ErrorCode::InvalidTransition,
                format!(
                    "SkillVersion.status cannot change from {:?} to {next:?}",
                    self.status
                ),
            ));
        }
        self.status = next;
        self.validate()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExperimentState {
    Draft,
    Baseline,
    Optimizing,
    Validating,
    Promoted,
    Rejected,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Experiment {
    pub schema_version: String,
    pub id: String,
    pub skill_id: String,
    pub baseline_version_id: String,
    #[serde(deserialize_with = "required_option")]
    pub candidate_version_id: Option<String>,
    pub dataset_manifest_hash: String,
    pub held_out_manifest_hash: String,
    pub seed: i64,
    pub state: ExperimentState,
    #[serde(deserialize_with = "required_option")]
    pub evaluation: Option<SkillEvaluation>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl Experiment {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        skill_id: impl Into<String>,
        baseline_version_id: impl Into<String>,
        dataset_manifest_hash: impl Into<String>,
        held_out_manifest_hash: impl Into<String>,
        seed: i64,
        created_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let experiment = Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            id: id.into(),
            skill_id: skill_id.into(),
            baseline_version_id: baseline_version_id.into(),
            candidate_version_id: None,
            dataset_manifest_hash: dataset_manifest_hash.into(),
            held_out_manifest_hash: held_out_manifest_hash.into(),
            seed,
            state: ExperimentState::Draft,
            evaluation: None,
            created_at,
        };
        experiment.validate()?;
        Ok(experiment)
    }

    pub fn begin_baseline(&mut self) -> DomainResult<()> {
        self.transition_to(ExperimentState::Baseline)
    }

    pub fn begin_optimizing(&mut self) -> DomainResult<()> {
        self.transition_to(ExperimentState::Optimizing)
    }

    pub fn attach_candidate(
        &mut self,
        candidate_version_id: impl Into<String>,
    ) -> DomainResult<()> {
        if self.state != ExperimentState::Optimizing {
            return Err(invalid_experiment_transition(
                &self.state,
                "attach candidate",
            ));
        }
        let candidate_version_id = candidate_version_id.into();
        require_nonempty(&candidate_version_id, "Experiment.candidate_version_id")?;
        if self.candidate_version_id.is_some() {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "Experiment.candidate_version_id is immutable once attached",
            ));
        }
        self.candidate_version_id = Some(candidate_version_id);
        self.validate()
    }

    pub fn attach_evaluation(&mut self, evaluation: SkillEvaluation) -> DomainResult<()> {
        if self.state != ExperimentState::Optimizing {
            return Err(invalid_experiment_transition(
                &self.state,
                "attach evaluation",
            ));
        }
        if self.evaluation.is_some() {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "Experiment.evaluation is immutable once attached",
            ));
        }
        let candidate = self.candidate_version_id.as_deref().ok_or_else(|| {
            DomainError::new(
                ErrorCode::PromotionGateFailed,
                "Experiment evaluation requires an imported candidate",
            )
        })?;
        if evaluation.candidate_version_id != candidate {
            return Err(DomainError::new(
                ErrorCode::PromotionGateFailed,
                "SkillEvaluation candidate does not match Experiment.candidate_version_id",
            ));
        }
        evaluation.validate()?;
        self.evaluation = Some(evaluation);
        self.state = ExperimentState::Validating;
        self.validate()
    }

    pub fn transition_to(&mut self, next: ExperimentState) -> DomainResult<()> {
        let allowed = matches!(
            (self.state, next),
            (
                ExperimentState::Draft,
                ExperimentState::Baseline | ExperimentState::Failed
            ) | (
                ExperimentState::Baseline,
                ExperimentState::Optimizing | ExperimentState::Failed
            ) | (
                ExperimentState::Optimizing,
                ExperimentState::Validating | ExperimentState::Rejected | ExperimentState::Failed
            ) | (
                ExperimentState::Validating,
                ExperimentState::Promoted | ExperimentState::Rejected | ExperimentState::Failed
            )
        );
        if !allowed {
            return Err(invalid_experiment_transition(&self.state, "transition"));
        }
        if next == ExperimentState::Validating {
            return Err(DomainError::new(
                ErrorCode::InvalidTransition,
                "Experiment.validating requires attach_evaluation",
            ));
        }
        if next == ExperimentState::Promoted
            && self
                .evaluation
                .as_ref()
                .is_none_or(|evaluation| !evaluation.gate_failures.is_empty())
        {
            return Err(DomainError::new(
                ErrorCode::PromotionGateFailed,
                "Experiment.promoted requires independent passing evaluation",
            ));
        }
        self.state = next;
        self.validate()
    }

    pub fn validate(&self) -> DomainResult<()> {
        validate_schema(&self.schema_version, "Experiment")?;
        for (field, value) in [
            ("Experiment.id", &self.id),
            ("Experiment.skill_id", &self.skill_id),
            ("Experiment.baseline_version_id", &self.baseline_version_id),
        ] {
            require_nonempty(value, field)?;
        }
        require_lowercase_hex(
            &self.dataset_manifest_hash,
            64,
            "Experiment.dataset_manifest_hash",
        )?;
        require_lowercase_hex(
            &self.held_out_manifest_hash,
            64,
            "Experiment.held_out_manifest_hash",
        )?;
        if let Some(candidate) = &self.candidate_version_id {
            require_nonempty(candidate, "Experiment.candidate_version_id")?;
        }
        if let Some(evaluation) = &self.evaluation {
            evaluation.validate()?;
            if evaluation.baseline_version_id.as_deref() != Some(&self.baseline_version_id)
                || evaluation.benchmark.dataset_manifest_hash() != self.dataset_manifest_hash
                || evaluation.benchmark.held_out_manifest_hash() != self.held_out_manifest_hash
                || evaluation.benchmark.seed != self.seed
            {
                return Err(DomainError::new(
                    ErrorCode::PromotionGateFailed,
                    "Experiment evaluation does not match its immutable baseline and benchmark",
                ));
            }
        }
        match self.state {
            ExperimentState::Draft | ExperimentState::Baseline
                if self.candidate_version_id.is_some() || self.evaluation.is_some() =>
            {
                return Err(DomainError::validation(
                    "draft/baseline Experiment cannot contain candidate evaluation",
                ));
            }
            ExperimentState::Optimizing if self.evaluation.is_some() => {
                return Err(DomainError::validation(
                    "optimizing Experiment cannot contain completed evaluation",
                ));
            }
            ExperimentState::Validating | ExperimentState::Promoted
                if self.candidate_version_id.is_none() || self.evaluation.is_none() =>
            {
                return Err(DomainError::validation(
                    "validating/promoted Experiment requires candidate and evaluation",
                ));
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillCase {
    pub id: String,
    pub required_text: String,
    pub forbidden_text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingSplit {
    pub manifest_hash: String,
    pub trajectory_count: u64,
    pub cases: Vec<SkillCase>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldOutSplit {
    pub manifest_hash: String,
    pub minimum_cases: u64,
    pub cases: Vec<SkillCase>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillEvaluatorIdentity {
    pub id: String,
    pub version: String,
    pub model: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillBenchmark {
    pub schema_version: String,
    pub benchmark_id: String,
    pub skill_id: String,
    pub baseline_version_id: String,
    pub training: TrainingSplit,
    pub held_out: HeldOutSplit,
    pub seed: i64,
    pub evaluator: SkillEvaluatorIdentity,
    pub metric: String,
    pub minimum_improvement: f64,
    pub content_hash: String,
}

impl SkillBenchmark {
    pub fn validate(&self) -> DomainResult<()> {
        validate_schema(&self.schema_version, "SkillBenchmark")?;
        for (field, value) in [
            ("SkillBenchmark.benchmark_id", &self.benchmark_id),
            ("SkillBenchmark.skill_id", &self.skill_id),
            (
                "SkillBenchmark.baseline_version_id",
                &self.baseline_version_id,
            ),
        ] {
            require_nonempty(value, field)?;
        }
        require_lowercase_hex(
            &self.training.manifest_hash,
            64,
            "SkillBenchmark.training.manifest_hash",
        )?;
        require_lowercase_hex(
            &self.held_out.manifest_hash,
            64,
            "SkillBenchmark.held_out.manifest_hash",
        )?;
        if self.training.trajectory_count == 0 || self.held_out.minimum_cases == 0 {
            return Err(DomainError::validation(
                "SkillBenchmark trajectory_count and minimum_cases must be positive",
            ));
        }
        validate_cases(&self.training.cases, "training")?;
        validate_cases(&self.held_out.cases, "held_out")?;
        for (field, value) in [
            ("SkillBenchmark.evaluator.id", &self.evaluator.id),
            ("SkillBenchmark.evaluator.version", &self.evaluator.version),
            ("SkillBenchmark.evaluator.model", &self.evaluator.model),
        ] {
            require_nonempty(value, field)?;
        }
        require_lowercase_hex(
            &self.evaluator.content_hash,
            64,
            "SkillBenchmark.evaluator.content_hash",
        )?;
        if self.metric != "required_text_accuracy"
            || !self.minimum_improvement.is_finite()
            || !(0.0..=1.0).contains(&self.minimum_improvement)
        {
            return Err(DomainError::validation(
                "SkillBenchmark metric or minimum_improvement is unsupported",
            ));
        }
        if self.held_out.manifest_hash != cases_manifest_hash(&self.held_out.cases)? {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "SkillBenchmark.held_out.manifest_hash does not match canonical held-out cases",
            ));
        }
        verify_document_hash(self, &self.content_hash, "SkillBenchmark.content_hash")
    }

    pub fn seal(&mut self) -> DomainResult<()> {
        self.held_out.manifest_hash = cases_manifest_hash(&self.held_out.cases)?;
        self.content_hash = document_hash(self)?;
        self.validate()
    }

    pub fn dataset_manifest_hash(&self) -> String {
        self.training.manifest_hash.clone()
    }

    pub fn held_out_manifest_hash(&self) -> String {
        self.held_out.manifest_hash.clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillOptimizerIdentity {
    pub name: String,
    pub version: String,
    pub model: String,
    pub process_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillEvaluation {
    pub schema_version: String,
    #[serde(deserialize_with = "required_option")]
    pub baseline_version_id: Option<String>,
    #[serde(deserialize_with = "required_option")]
    pub baseline_content_hash: Option<String>,
    pub candidate_version_id: String,
    pub candidate_content_hash: String,
    pub training_bundle_hash: String,
    pub optimizer: SkillOptimizerIdentity,
    pub benchmark: SkillBenchmark,
    #[serde(deserialize_with = "required_option")]
    pub baseline_training_score: Option<f64>,
    pub candidate_training_score: f64,
    #[serde(deserialize_with = "required_option")]
    pub baseline_held_out_score: Option<f64>,
    pub candidate_held_out_score: f64,
    pub gate_failures: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub content_hash: String,
}

impl SkillEvaluation {
    pub fn new(
        baseline: Option<&SkillVersion>,
        candidate: &SkillVersion,
        benchmark: SkillBenchmark,
        training_bundle_hash: impl Into<String>,
        optimizer: SkillOptimizerIdentity,
        created_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        benchmark.validate()?;
        candidate.validate()?;
        if let Some(baseline) = baseline {
            baseline.validate()?;
        }
        if benchmark.evaluator != skill_evaluator_identity() {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "SkillEvaluation requires the content-pinned built-in skill evaluator",
            ));
        }
        if benchmark.skill_id != candidate.skill_id
            || baseline.is_some_and(|version| benchmark.baseline_version_id != version.version_id)
        {
            return Err(DomainError::new(
                ErrorCode::PromotionGateFailed,
                "SkillEvaluation baseline or skill identity does not match its benchmark",
            ));
        }
        let training_bundle_hash = training_bundle_hash.into();
        require_lowercase_hex(
            &training_bundle_hash,
            64,
            "SkillEvaluation.training_bundle_hash",
        )?;
        if training_bundle_hash != benchmark.training.manifest_hash {
            return Err(DomainError::new(
                ErrorCode::PromotionGateFailed,
                "SkillEvaluation training bundle hash does not match the benchmark training manifest",
            ));
        }
        validate_optimizer(&optimizer)?;
        let baseline_training_score =
            baseline.map(|version| score(version, &benchmark.training.cases));
        let candidate_training_score = score(candidate, &benchmark.training.cases);
        let baseline_held_out_score =
            baseline.map(|version| score(version, &benchmark.held_out.cases));
        let candidate_held_out_score = score(candidate, &benchmark.held_out.cases);
        let mut gate_failures = Vec::new();
        if baseline.is_none() {
            gate_failures.push("missing_baseline".to_owned());
        }
        if baseline.is_some_and(|version| version.content_hash == candidate.content_hash) {
            gate_failures.push("unchanged_candidate".to_owned());
        }
        if benchmark.held_out.cases.len() < benchmark.held_out.minimum_cases as usize {
            gate_failures.push("insufficient_held_out_data".to_owned());
        }
        if let Some(baseline_score) = baseline_training_score
            && candidate_training_score < baseline_score
        {
            gate_failures.push("training_regression".to_owned());
        }
        if let Some(baseline_score) = baseline_held_out_score {
            if candidate_held_out_score < baseline_score {
                gate_failures.push("held_out_regression".to_owned());
            } else if candidate_held_out_score == baseline_score
                && benchmark.minimum_improvement == 0.0
            {
                gate_failures.push("tied_held_out_score".to_owned());
            } else if candidate_held_out_score <= baseline_score + benchmark.minimum_improvement {
                gate_failures.push("insufficient_improvement".to_owned());
            }
        }
        gate_failures.sort();
        gate_failures.dedup();
        let mut evaluation = Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            baseline_version_id: baseline.map(|version| version.version_id.clone()),
            baseline_content_hash: baseline.map(|version| version.content_hash.clone()),
            candidate_version_id: candidate.version_id.clone(),
            candidate_content_hash: candidate.content_hash.clone(),
            training_bundle_hash,
            optimizer,
            benchmark,
            baseline_training_score,
            candidate_training_score,
            baseline_held_out_score,
            candidate_held_out_score,
            gate_failures,
            created_at,
            content_hash: String::new(),
        };
        evaluation.content_hash = document_hash(&evaluation)?;
        evaluation.validate()?;
        Ok(evaluation)
    }

    pub fn validate(&self) -> DomainResult<()> {
        validate_schema(&self.schema_version, "SkillEvaluation")?;
        require_nonempty(
            &self.candidate_version_id,
            "SkillEvaluation.candidate_version_id",
        )?;
        require_lowercase_hex(
            &self.candidate_content_hash,
            64,
            "SkillEvaluation.candidate_content_hash",
        )?;
        require_lowercase_hex(
            &self.training_bundle_hash,
            64,
            "SkillEvaluation.training_bundle_hash",
        )?;
        validate_optimizer(&self.optimizer)?;
        self.benchmark.validate()?;
        for (field, value) in [
            ("baseline_training_score", self.baseline_training_score),
            ("baseline_held_out_score", self.baseline_held_out_score),
        ] {
            if value.is_some_and(|score| !score.is_finite() || !(0.0..=1.0).contains(&score)) {
                return Err(DomainError::validation(format!(
                    "SkillEvaluation.{field} must be within zero and one"
                )));
            }
        }
        for (field, value) in [
            ("candidate_training_score", self.candidate_training_score),
            ("candidate_held_out_score", self.candidate_held_out_score),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(DomainError::validation(format!(
                    "SkillEvaluation.{field} must be within zero and one"
                )));
            }
        }
        if self
            .gate_failures
            .iter()
            .any(|reason| !valid_reason(reason))
        {
            return Err(DomainError::validation(
                "SkillEvaluation.gate_failures contains an invalid reason code",
            ));
        }
        if self.baseline_version_id.is_some() != self.baseline_content_hash.is_some()
            || self.baseline_training_score.is_some() != self.baseline_held_out_score.is_some()
            || self.baseline_version_id.is_some() != self.baseline_training_score.is_some()
        {
            return Err(DomainError::validation(
                "SkillEvaluation baseline identity and scores must be consistently present",
            ));
        }
        if let Some(hash) = &self.baseline_content_hash {
            require_lowercase_hex(hash, 64, "SkillEvaluation.baseline_content_hash")?;
        }
        verify_document_hash(self, &self.content_hash, "SkillEvaluation.content_hash")
    }

    pub fn verify_against(
        &self,
        baseline: Option<&SkillVersion>,
        candidate: &SkillVersion,
    ) -> DomainResult<()> {
        let expected = Self::new(
            baseline,
            candidate,
            self.benchmark.clone(),
            self.training_bundle_hash.clone(),
            self.optimizer.clone(),
            self.created_at,
        )?;
        if expected != *self {
            return Err(DomainError::new(
                ErrorCode::PromotionGateFailed,
                "stored SkillEvaluation does not reproduce from immutable content and benchmark",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillDecisionKind {
    Promoted,
    Rejected,
    RolledBack,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillDecision {
    pub schema_version: String,
    pub decision_id: String,
    #[serde(deserialize_with = "required_option")]
    pub experiment_id: Option<String>,
    pub skill_id: String,
    #[serde(rename = "decision")]
    pub kind: SkillDecisionKind,
    pub reason_code: String,
    #[serde(deserialize_with = "required_option")]
    pub from_version_id: Option<String>,
    #[serde(deserialize_with = "required_option")]
    pub target_version_id: Option<String>,
    #[serde(deserialize_with = "required_option")]
    pub target_content_hash: Option<String>,
    #[serde(deserialize_with = "required_option")]
    pub evaluation: Option<SkillEvaluation>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub content_hash: String,
}

impl SkillDecision {
    pub fn promoted(
        decision_id: impl Into<String>,
        experiment_id: impl Into<String>,
        evaluation: SkillEvaluation,
        created_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let mut decision = Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            decision_id: decision_id.into(),
            experiment_id: Some(experiment_id.into()),
            skill_id: evaluation.benchmark.skill_id.clone(),
            kind: SkillDecisionKind::Promoted,
            reason_code: "independent_gate_passed".to_owned(),
            from_version_id: evaluation.baseline_version_id.clone(),
            target_version_id: Some(evaluation.candidate_version_id.clone()),
            target_content_hash: Some(evaluation.candidate_content_hash.clone()),
            evaluation: Some(evaluation),
            created_at,
            content_hash: String::new(),
        };
        decision.content_hash = document_hash(&decision)?;
        decision.validate()?;
        Ok(decision)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rejected(
        decision_id: impl Into<String>,
        experiment_id: impl Into<String>,
        skill_id: impl Into<String>,
        reason_code: impl Into<String>,
        from_version_id: Option<String>,
        target_version_id: Option<String>,
        target_content_hash: Option<String>,
        evaluation: Option<SkillEvaluation>,
        created_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let mut decision = Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            decision_id: decision_id.into(),
            experiment_id: Some(experiment_id.into()),
            skill_id: skill_id.into(),
            kind: SkillDecisionKind::Rejected,
            reason_code: reason_code.into(),
            from_version_id,
            target_version_id,
            target_content_hash,
            evaluation,
            created_at,
            content_hash: String::new(),
        };
        decision.content_hash = document_hash(&decision)?;
        decision.validate()?;
        Ok(decision)
    }

    pub fn rolled_back(
        decision_id: impl Into<String>,
        skill_id: impl Into<String>,
        from_version_id: impl Into<String>,
        target_version_id: impl Into<String>,
        target_content_hash: impl Into<String>,
        created_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let mut decision = Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            decision_id: decision_id.into(),
            experiment_id: None,
            skill_id: skill_id.into(),
            kind: SkillDecisionKind::RolledBack,
            reason_code: "operator_requested".to_owned(),
            from_version_id: Some(from_version_id.into()),
            target_version_id: Some(target_version_id.into()),
            target_content_hash: Some(target_content_hash.into()),
            evaluation: None,
            created_at,
            content_hash: String::new(),
        };
        decision.content_hash = document_hash(&decision)?;
        decision.validate()?;
        Ok(decision)
    }

    pub fn validate(&self) -> DomainResult<()> {
        validate_schema(&self.schema_version, "SkillDecision")?;
        require_nonempty(&self.decision_id, "SkillDecision.decision_id")?;
        require_nonempty(&self.skill_id, "SkillDecision.skill_id")?;
        for value in [
            &self.experiment_id,
            &self.from_version_id,
            &self.target_version_id,
        ]
        .into_iter()
        .flatten()
        {
            require_nonempty(value, "SkillDecision optional identity")?;
        }
        if !valid_reason(&self.reason_code) {
            return Err(DomainError::validation(
                "SkillDecision.reason_code is invalid",
            ));
        }
        if let Some(hash) = &self.target_content_hash {
            require_lowercase_hex(hash, 64, "SkillDecision.target_content_hash")?;
        }
        if let Some(evaluation) = &self.evaluation {
            evaluation.validate()?;
        }
        match self.kind {
            SkillDecisionKind::Promoted => {
                let evaluation = self.evaluation.as_ref().ok_or_else(|| {
                    DomainError::new(
                        ErrorCode::PromotionGateFailed,
                        "promotion requires evaluation",
                    )
                })?;
                if self.reason_code != "independent_gate_passed"
                    || !evaluation.gate_failures.is_empty()
                {
                    return Err(DomainError::new(
                        ErrorCode::PromotionGateFailed,
                        "promotion requires independent_gate_passed and no gate failures",
                    ));
                }
                if self.experiment_id.is_none()
                    || self.from_version_id != evaluation.baseline_version_id
                    || self.target_version_id.as_deref() != Some(&evaluation.candidate_version_id)
                    || self.target_content_hash != Some(evaluation.candidate_content_hash.clone())
                    || self.skill_id != evaluation.benchmark.skill_id
                {
                    return Err(DomainError::new(
                        ErrorCode::PromotionGateFailed,
                        "promotion decision identity does not match its evaluation",
                    ));
                }
            }
            SkillDecisionKind::Rejected => {
                if self.experiment_id.is_none() || self.from_version_id.is_none() {
                    return Err(DomainError::validation(
                        "rejection requires experiment and previous current identities",
                    ));
                }
                if let Some(evaluation) = &self.evaluation {
                    if evaluation.gate_failures.is_empty()
                        || !evaluation.gate_failures.contains(&self.reason_code)
                        || self.skill_id != evaluation.benchmark.skill_id
                        || self.from_version_id != evaluation.baseline_version_id
                        || self.target_version_id.as_deref()
                            != Some(&evaluation.candidate_version_id)
                        || self.target_content_hash
                            != Some(evaluation.candidate_content_hash.clone())
                    {
                        return Err(DomainError::new(
                            ErrorCode::PromotionGateFailed,
                            "evaluation rejection reason must identify an actual gate failure",
                        ));
                    }
                } else if !self.reason_code.starts_with("adapter_") {
                    return Err(DomainError::validation(
                        "rejection without evaluation must use an adapter reason code",
                    ));
                }
            }
            SkillDecisionKind::RolledBack => {
                if self.experiment_id.is_some()
                    || self.evaluation.is_some()
                    || self.from_version_id.is_none()
                    || self.target_version_id.is_none()
                    || self.target_content_hash.is_none()
                {
                    return Err(DomainError::validation(
                        "rollback requires previous/target versions and no experiment evaluation",
                    ));
                }
            }
        }
        verify_document_hash(self, &self.content_hash, "SkillDecision.content_hash")
    }
}

pub fn skill_evaluator_identity() -> SkillEvaluatorIdentity {
    SkillEvaluatorIdentity {
        id: "skill-text-fixture".to_owned(),
        version: "1.0.0".to_owned(),
        model: "deterministic-skill-text-v1".to_owned(),
        content_hash: sha256(include_bytes!("skill.rs")),
    }
}

fn score(version: &SkillVersion, cases: &[SkillCase]) -> f64 {
    if cases.is_empty() {
        return 0.0;
    }
    let passed = cases
        .iter()
        .filter(|case| {
            version.content.contains(&case.required_text)
                && (case.forbidden_text.is_empty()
                    || !version.content.contains(&case.forbidden_text))
        })
        .count();
    passed as f64 / cases.len() as f64
}

fn cases_manifest_hash(cases: &[SkillCase]) -> DomainResult<String> {
    let value = serde_json::to_value(cases)
        .map_err(|_| DomainError::validation("SkillBenchmark cases cannot be converted to JSON"))?;
    let canonical = serde_json::to_vec(&value)
        .map_err(|_| DomainError::validation("SkillBenchmark cases cannot be canonicalized"))?;
    Ok(sha256(&canonical))
}

fn validate_cases(cases: &[SkillCase], split: &str) -> DomainResult<()> {
    if cases.len() > MAX_BENCHMARK_CASES {
        return Err(DomainError::validation(
            "SkillBenchmark contains too many cases",
        ));
    }
    let mut ids = std::collections::BTreeSet::new();
    for case in cases {
        require_nonempty(&case.id, "SkillCase.id")?;
        require_nonempty(&case.required_text, "SkillCase.required_text")?;
        if !ids.insert(&case.id)
            || case.required_text.len() > MAX_CASE_TEXT_BYTES
            || case.forbidden_text.len() > MAX_CASE_TEXT_BYTES
        {
            return Err(DomainError::validation(format!(
                "SkillBenchmark.{split} cases must have unique IDs and bounded text"
            )));
        }
    }
    Ok(())
}

fn validate_optimizer(optimizer: &SkillOptimizerIdentity) -> DomainResult<()> {
    for (field, value) in [
        ("SkillOptimizerIdentity.name", &optimizer.name),
        ("SkillOptimizerIdentity.version", &optimizer.version),
        ("SkillOptimizerIdentity.model", &optimizer.model),
    ] {
        require_nonempty(value, field)?;
    }
    require_lowercase_hex(
        &optimizer.process_hash,
        64,
        "SkillOptimizerIdentity.process_hash",
    )
}

fn validate_schema(version: &str, entity: &str) -> DomainResult<()> {
    if version != SCHEMA_VERSION {
        return Err(DomainError::new(
            ErrorCode::SchemaVersionUnsupported,
            format!("{entity}.schema_version must be exact version 1.0"),
        ));
    }
    Ok(())
}

fn validate_version_label(version: &str) -> DomainResult<()> {
    let mut build_parts = version.split('+');
    let core_and_prerelease = build_parts.next().unwrap_or_default();
    let build = build_parts.next();
    let multiple_build_markers = build_parts.next().is_some();
    let (core, prerelease) = core_and_prerelease
        .split_once('-')
        .map_or((core_and_prerelease, None), |(core, prerelease)| {
            (core, Some(prerelease))
        });
    let valid_core = {
        let parts = core.split('.').collect::<Vec<_>>();
        parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    };
    if !valid_core
        || multiple_build_markers
        || prerelease.is_some_and(|value| !valid_semver_identifiers(value))
        || build.is_some_and(|value| !valid_semver_identifiers(value))
    {
        return Err(DomainError::validation(
            "SkillVersion.version must use semver major.minor.patch with optional prerelease/build",
        ));
    }
    Ok(())
}

fn valid_semver_identifiers(value: &str) -> bool {
    !value.is_empty()
        && value.split('.').all(|identifier| {
            !identifier.is_empty()
                && identifier
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn valid_reason(reason: &str) -> bool {
    let mut bytes = reason.bytes();
    bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn invalid_experiment_transition(state: &ExperimentState, action: &str) -> DomainError {
    DomainError::new(
        ErrorCode::InvalidTransition,
        format!("Experiment.state {state:?} does not permit {action}"),
    )
}

fn document_hash<T: Serialize>(document: &T) -> DomainResult<String> {
    let mut value = serde_json::to_value(document)
        .map_err(|_| DomainError::validation("skill document cannot be serialized"))?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| DomainError::validation("skill document must be a JSON object"))?;
    object.remove("content_hash");
    let canonical = serde_json::to_string(&value)
        .map_err(|_| DomainError::validation("skill document cannot be canonicalized"))?;
    Ok(sha256(canonical.as_bytes()))
}

fn verify_document_hash<T: Serialize>(
    document: &T,
    supplied: &str,
    field: &str,
) -> DomainResult<()> {
    require_lowercase_hex(supplied, 64, field)?;
    if document_hash(document)? != supplied {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            format!("{field} does not match canonical document content"),
        ));
    }
    Ok(())
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}
