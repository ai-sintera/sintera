//! Immutable skill versions, experiments, promotion, rollback, and reproducible decisions.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use sintera_domain::{
    DomainError, DomainResult, ErrorCode, Experiment, ExperimentState, OffsetDateTime, Skill,
    SkillBenchmark, SkillDecision, SkillDecisionKind, SkillEvaluation, SkillManifest, SkillVersion,
    SkillVersionStatus, skill_evaluator_identity,
};
use sintera_skillopt_adapter::{
    SkillOptAdapter, SkillOptInput, SkillOptLimits, SkillOptStatus, SkillRef, TrainingBundleRef,
};
use sintera_storage::{StorageError, Store};

pub const FIXTURE_SKILL_ID: &str = "fixture-skill";
pub const FIXTURE_SKILL_CONTENT: &str = "Run checks.";

/// Open an existing repository registry without creating state on an invalid decision request.
pub fn open_registry(repository: &Path) -> DomainResult<Store> {
    let repository = repository
        .canonicalize()
        .map_err(|_| DomainError::new(ErrorCode::NotFound, "repository cannot be canonicalized"))?;
    if !repository.is_dir() {
        return Err(DomainError::validation(
            "registry repository must be a directory",
        ));
    }
    let database = repository.join(".sintera/sintera.db");
    if !database.is_file()
        || std::fs::symlink_metadata(&database)
            .map_err(|_| DomainError::new(ErrorCode::NotFound, "skill registry does not exist"))?
            .file_type()
            .is_symlink()
    {
        return Err(DomainError::new(
            ErrorCode::NotFound,
            "skill registry does not exist in this repository",
        ));
    }
    let canonical_database = database.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "skill registry cannot be canonicalized",
        )
    })?;
    if !canonical_database.starts_with(&repository) {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "skill registry path escapes the repository",
        ));
    }
    Store::open(canonical_database).map_err(map_storage)
}

pub fn fixture_evaluator_version_id() -> DomainResult<String> {
    let pack = sintera_evaluator::fixture_evaluator_pack()?;
    Ok(format!(
        "{}@{}+{}",
        pack.id,
        pack.version,
        &pack.content_hash[..16]
    ))
}

pub fn fixture_benchmark() -> DomainResult<SkillBenchmark> {
    let benchmark: SkillBenchmark = serde_json::from_str(include_str!("skill_benchmark.json"))
        .map_err(|_| DomainError::validation("packaged skill benchmark is invalid JSON"))?;
    benchmark.validate()?;
    if benchmark.evaluator != skill_evaluator_identity() {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "packaged skill benchmark evaluator identity does not match the scoring source",
        ));
    }
    let baseline_hash = sha256(FIXTURE_SKILL_CONTENT.as_bytes());
    if benchmark.baseline_version_id != format!("fixture-skill-version-{}", &baseline_hash[..16]) {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "packaged skill benchmark baseline does not match fixture content",
        ));
    }
    Ok(benchmark)
}

/// Register the deterministic execution baseline before a real local Run is admitted.
pub fn ensure_fixture_baseline(store: &mut Store) -> DomainResult<SkillVersion> {
    if let Some(skill) = store.skill(FIXTURE_SKILL_ID).map_err(map_storage)? {
        if skill.name != "Deterministic fixture skill" {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "fixture skill identity already exists with a different name",
            ));
        }
        let current = store
            .skill_version(&skill.current_version_id)
            .map_err(map_storage)?
            .ok_or_else(|| not_found("SkillVersion", &skill.current_version_id))?;
        if current.status == SkillVersionStatus::Accepted {
            return Ok(current);
        }
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "fixture skill current version is not accepted",
        ));
    }
    let content_hash = sha256(FIXTURE_SKILL_CONTENT.as_bytes());
    let version_id = format!("fixture-skill-version-{}", &content_hash[..16]);
    let version = SkillVersion::new(
        FIXTURE_SKILL_ID,
        &version_id,
        "0.1.0",
        FIXTURE_SKILL_CONTENT,
        None,
        SkillVersionStatus::Accepted,
        OffsetDateTime::UNIX_EPOCH,
    )?;
    let skill = Skill::new(
        FIXTURE_SKILL_ID,
        "Deterministic fixture skill",
        &version_id,
        OffsetDateTime::UNIX_EPOCH,
    )?;
    store
        .register_skill(skill, version.clone())
        .map_err(map_storage)?;
    Ok(version)
}

/// Allocate a stable Sintera-owned version ID from the exact candidate content.
pub fn candidate_version_id(skill_id: &str, content: &str) -> String {
    let digest = sha256(content.as_bytes());
    format!("{skill_id}-candidate-{}", &digest[..16])
}

#[derive(Debug, Clone)]
pub struct SkillExperimentRequest {
    pub benchmark: SkillBenchmark,
    pub candidate_version: String,
    pub training_bundle: TrainingBundleRef,
    pub staging_root: PathBuf,
    pub output_path: String,
    pub limits: SkillOptLimits,
    pub created_at: OffsetDateTime,
}

/// Run or resume one bounded optimization experiment and independently evaluate its candidate.
pub fn run_experiment(
    store: &mut Store,
    adapter: &SkillOptAdapter,
    request: SkillExperimentRequest,
) -> DomainResult<Experiment> {
    request.benchmark.validate()?;
    if request.benchmark.evaluator != skill_evaluator_identity() {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "experiment requires the content-pinned built-in skill evaluator",
        ));
    }
    let baseline_id = request.benchmark.baseline_version_id.clone();
    let skill_id = request.benchmark.skill_id.clone();
    let baseline = store
        .skill_version(&baseline_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("SkillVersion", &baseline_id))?;
    let skill = store
        .skill(&skill_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("Skill", &skill_id))?;
    let experiment_id = skill_experiment_id(
        &baseline_id,
        &request,
        adapter.optimizer().process_hash.as_str(),
    );
    let existing_experiment = store.experiment(&experiment_id).map_err(map_storage)?;
    let baseline_allowed = if existing_experiment.is_some() {
        baseline.skill_id == skill_id
            && matches!(
                baseline.status,
                SkillVersionStatus::Accepted | SkillVersionStatus::Superseded
            )
    } else {
        baseline.skill_id == skill_id
            && baseline.status == SkillVersionStatus::Accepted
            && skill.current_version_id == baseline_id
    };
    if !baseline_allowed
        || request.training_bundle.manifest_hash != request.benchmark.training.manifest_hash
        || request.training_bundle.trajectory_count != request.benchmark.training.trajectory_count
    {
        return Err(DomainError::new(
            ErrorCode::PromotionGateFailed,
            "experiment baseline is not current or training manifest does not match its benchmark",
        ));
    }
    let mut experiment = Experiment::new(
        &experiment_id,
        &skill_id,
        &baseline_id,
        &request.benchmark.training.manifest_hash,
        &request.benchmark.held_out.manifest_hash,
        request.benchmark.seed,
        request.created_at,
    )?;
    if let Some(existing) = existing_experiment {
        if existing.baseline_version_id != baseline_id
            || existing.skill_id != skill_id
            || existing.dataset_manifest_hash != request.benchmark.training.manifest_hash
            || existing.held_out_manifest_hash != request.benchmark.held_out.manifest_hash
            || existing.seed != request.benchmark.seed
        {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "resumed experiment does not match its immutable request",
            ));
        }
        if existing.state == ExperimentState::Validating {
            let evaluation = existing.evaluation.clone().ok_or_else(|| {
                DomainError::new(
                    ErrorCode::EvidenceImmutable,
                    "validating experiment is missing independent evaluation",
                )
            })?;
            if evaluation.gate_failures.is_empty() {
                return Ok(existing);
            }
            let reason = rejection_gate_reason(&evaluation.gate_failures)
                .map(str::to_owned)
                .ok_or_else(|| {
                    DomainError::new(
                        ErrorCode::PromotionGateFailed,
                        "validating experiment contains an unknown gate failure",
                    )
                })?;
            return reject_experiment(store, existing, &reason, Some(evaluation));
        }
        if matches!(
            existing.state,
            ExperimentState::Promoted | ExperimentState::Rejected
        ) {
            return Ok(existing);
        }
        experiment = existing;
    } else {
        experiment.begin_baseline()?;
        store
            .save_experiment(experiment.clone())
            .map_err(map_storage)?;
    }
    if experiment.state == ExperimentState::Baseline {
        experiment.begin_optimizing()?;
        store
            .save_experiment(experiment.clone())
            .map_err(map_storage)?;
    }
    if experiment.state != ExperimentState::Optimizing {
        return Err(DomainError::new(
            ErrorCode::InvalidTransition,
            "only an optimizing experiment can launch or resume SkillOpt",
        ));
    }
    let input = SkillOptInput {
        schema_version: "1.0".to_owned(),
        experiment_id: experiment_id.clone(),
        baseline_version_id: baseline_id.clone(),
        skill: SkillRef {
            id: baseline.skill_id.clone(),
            version_id: baseline.version_id.clone(),
            content: baseline.content.clone(),
            content_hash: baseline.content_hash.clone(),
        },
        training_bundle: request.training_bundle.clone(),
        held_out_manifest_hash: request.benchmark.held_out.manifest_hash.clone(),
        seed: request.benchmark.seed,
        limits: request.limits.clone(),
        output_path: experiment_output_path(&request.output_path, &experiment_id)?,
        created_at: request.created_at,
    };
    input.validate()?;
    let output_exists = request.staging_root.join(&input.output_path).exists();
    let result = if output_exists {
        adapter.read_output(&input, &request.staging_root)
    } else {
        adapter.run(&input, &request.staging_root)
    };
    let result = match result {
        Ok(result) => result,
        Err(error) => {
            return reject_experiment(store, experiment, adapter_rejection_reason(&error), None);
        }
    };
    if result.output.status == SkillOptStatus::NoChange {
        return reject_experiment(store, experiment, "adapter_no_change", None);
    }
    let candidate = result.output.candidate.ok_or_else(|| {
        DomainError::validation("SkillOpt candidate status has no candidate content")
    })?;
    let version = SkillVersion::new(
        &skill_id,
        candidate_version_id(&skill_id, &candidate.content),
        &request.candidate_version,
        &candidate.content,
        Some(baseline_id.clone()),
        SkillVersionStatus::Candidate,
        request.created_at,
    )?;
    store
        .register_candidate(version.clone())
        .map_err(map_storage)?;
    if let Some(existing_id) = &experiment.candidate_version_id {
        if *existing_id != version.version_id {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "resumed experiment produced a different candidate identity",
            ));
        }
    } else {
        experiment.attach_candidate(version.version_id.clone())?;
        store
            .save_experiment(experiment.clone())
            .map_err(map_storage)?;
    }
    let evaluation = sintera_evaluator::evaluate_skill(sintera_evaluator::SkillEvaluationRequest {
        baseline: Some(baseline),
        candidate: version,
        benchmark: request.benchmark.clone(),
        training_bundle_hash: input.training_bundle.sha256,
        optimizer: result.optimizer,
        evaluated_at: OffsetDateTime::now_utc(),
    });
    let evaluation = match evaluation {
        Ok(evaluation) => evaluation,
        Err(error) => {
            return reject_experiment(store, experiment, adapter_rejection_reason(&error), None);
        }
    };
    let gate_failures = evaluation.gate_failures.clone();
    experiment.attach_evaluation(evaluation.clone())?;
    store
        .save_experiment(experiment.clone())
        .map_err(map_storage)?;
    if gate_failures.is_empty() {
        return Ok(experiment);
    }
    let reason = rejection_gate_reason(&gate_failures).ok_or_else(|| {
        DomainError::new(
            ErrorCode::PromotionGateFailed,
            "independent evaluation returned an unknown gate failure",
        )
    })?;
    reject_experiment(store, experiment, reason, Some(evaluation))
}

fn reject_experiment(
    store: &mut Store,
    experiment: Experiment,
    reason: &str,
    evaluation: Option<SkillEvaluation>,
) -> DomainResult<Experiment> {
    let target_hash = experiment
        .candidate_version_id
        .as_deref()
        .map(|id| {
            store
                .skill_version(id)
                .map_err(map_storage)?
                .ok_or_else(|| not_found("SkillVersion", id))
                .map(|version| version.content_hash)
        })
        .transpose()?;
    let evidence_hash = evaluation
        .as_ref()
        .map(|evaluation| evaluation.content_hash.as_str())
        .unwrap_or("adapter");
    let id = decision_id("reject", &[&experiment.id, reason, evidence_hash]);
    if store.skill_decision(&id).map_err(map_storage)?.is_some() {
        return store
            .experiment(&experiment.id)
            .map_err(map_storage)?
            .ok_or_else(|| not_found("Experiment", &experiment.id));
    }
    let decision = SkillDecision::rejected(
        id,
        &experiment.id,
        &experiment.skill_id,
        reason,
        Some(experiment.baseline_version_id.clone()),
        experiment.candidate_version_id.clone(),
        target_hash,
        evaluation,
        OffsetDateTime::now_utc(),
    )?;
    store.record_skill_decision(decision).map_err(map_storage)?;
    store
        .experiment(&experiment.id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("Experiment", &experiment.id))
}

fn rejection_gate_reason(failures: &[String]) -> Option<&str> {
    [
        "unchanged_candidate",
        "missing_baseline",
        "insufficient_held_out_data",
        "held_out_regression",
        "training_regression",
        "tied_held_out_score",
        "insufficient_improvement",
    ]
    .into_iter()
    .find(|reason| failures.iter().any(|failure| failure == reason))
}

fn adapter_rejection_reason(error: &DomainError) -> &'static str {
    match error.code() {
        ErrorCode::SchemaVersionUnsupported => "adapter_schema_version_unsupported",
        ErrorCode::ContractValidationFailed => "adapter_contract_validation_failed",
        ErrorCode::PolicyDenied => "adapter_policy_denied",
        ErrorCode::ProcessTimeout => "adapter_process_timeout",
        ErrorCode::PromotionGateFailed => "adapter_evaluation_failed",
        _ => "adapter_execution_failed",
    }
}

pub fn experiment_output_path(base: &str, experiment_id: &str) -> DomainResult<String> {
    if experiment_id.is_empty()
        || experiment_id == "."
        || experiment_id == ".."
        || experiment_id.contains(['/', '\\'])
    {
        return Err(DomainError::validation(
            "experiment output identity must be a single safe path component",
        ));
    }
    let base = Path::new(base);
    let filename = base
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| DomainError::validation("experiment output path must name a file"))?;
    let parent = base.parent().and_then(|path| path.to_str()).unwrap_or("");
    let mut output = PathBuf::from(parent);
    output.push(experiment_id);
    output.push(filename);
    output
        .to_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| DomainError::validation("experiment output path must be UTF-8"))
}

pub fn skill_experiment_id(
    baseline_id: &str,
    request: &SkillExperimentRequest,
    process_hash: &str,
) -> String {
    let parts = [
        baseline_id,
        &request.benchmark.content_hash,
        &request.training_bundle.sha256,
        process_hash,
    ];
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update([0]);
        hasher.update(part.as_bytes());
    }
    format!("experiment-{}", &format!("{:x}", hasher.finalize())[..16])
}

pub fn promote_experiment(store: &mut Store, experiment_id: &str) -> DomainResult<SkillManifest> {
    let experiment = store
        .experiment(experiment_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("Experiment", experiment_id))?;
    let evaluation = experiment.evaluation.clone().ok_or_else(|| {
        DomainError::new(
            ErrorCode::PromotionGateFailed,
            "promotion requires attached independent evaluation",
        )
    })?;
    let decision_id = decision_id("promote", &[experiment_id, &evaluation.content_hash]);
    if let Some(existing) = store.skill_decision(&decision_id).map_err(map_storage)? {
        let target_id = existing.target_version_id.as_deref().ok_or_else(|| {
            DomainError::validation("stored promotion decision has no target version")
        })?;
        let target = store
            .skill_version(target_id)
            .map_err(map_storage)?
            .ok_or_else(|| not_found("SkillVersion", target_id))?;
        let skill = store
            .skill(&existing.skill_id)
            .map_err(map_storage)?
            .ok_or_else(|| not_found("Skill", &existing.skill_id))?;
        if skill.current_version_id != target_id || target.status != SkillVersionStatus::Accepted {
            return Err(DomainError::new(
                ErrorCode::PromotionGateFailed,
                "historical promotion is superseded and cannot be reported as current",
            ));
        }
        return Ok(target.manifest());
    }
    let decision = SkillDecision::promoted(
        decision_id,
        experiment_id,
        evaluation,
        OffsetDateTime::now_utc(),
    )?;
    store.record_skill_decision(decision).map_err(map_storage)?;
    Ok(current_version(store, &experiment.skill_id)?.manifest())
}

pub fn rollback_skill(
    store: &mut Store,
    skill_id: &str,
    target_version_id: &str,
) -> DomainResult<SkillManifest> {
    let target = store
        .skill_version(target_version_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("SkillVersion", target_version_id))?;
    if target.skill_id != skill_id {
        return Err(not_found("SkillVersion", target_version_id));
    }
    let skill = store
        .skill(skill_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("Skill", skill_id))?;
    if skill.current_version_id == target_version_id {
        let rolled_back = store
            .skill_decisions(skill_id)
            .map_err(map_storage)?
            .into_iter()
            .any(|decision| {
                decision.kind == SkillDecisionKind::RolledBack
                    && decision.target_version_id.as_deref() == Some(target_version_id)
            });
        if target.status != SkillVersionStatus::Accepted || !rolled_back {
            return Err(DomainError::new(
                ErrorCode::InvalidTransition,
                "rollback target is already current without a matching rollback decision",
            ));
        }
        return Ok(target.manifest());
    }
    let sequence = store.skill_decisions(skill_id).map_err(map_storage)?.len();
    let decision_id = decision_id(
        "rollback",
        &[
            skill_id,
            &skill.current_version_id,
            target_version_id,
            &sequence.to_string(),
        ],
    );
    let decision = SkillDecision::rolled_back(
        decision_id,
        skill_id,
        &skill.current_version_id,
        target_version_id,
        &target.content_hash,
        OffsetDateTime::now_utc(),
    )?;
    store.record_skill_decision(decision).map_err(map_storage)?;
    Ok(current_version(store, skill_id)?.manifest())
}

/// Recompute a stored decision without launching an optimizer or trusting its metrics.
pub fn replay_decision(store: &Store, decision_id: &str) -> DomainResult<SkillDecision> {
    let decision = store
        .skill_decision(decision_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("SkillDecision", decision_id))?;
    let skill = store
        .skill(&decision.skill_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("Skill", &decision.skill_id))?;
    let versions = store
        .skill_versions(&decision.skill_id)
        .map_err(map_storage)?;
    let history = store
        .skill_decisions(&decision.skill_id)
        .map_err(map_storage)?;
    let mut roots = versions
        .iter()
        .filter(|version| version.parent_version_id.is_none());
    let (Some(root), None) = (roots.next(), roots.next()) else {
        return Err(replay_error(
            "skill registry must have exactly one genesis version",
        ));
    };
    let mut current = root.version_id.clone();
    let mut statuses = std::collections::BTreeMap::new();
    for version in &versions {
        statuses.insert(
            version.version_id.clone(),
            if version.parent_version_id.is_none() {
                SkillVersionStatus::Accepted
            } else {
                SkillVersionStatus::Candidate
            },
        );
    }
    for item in &history {
        let from = item
            .from_version_id
            .as_deref()
            .ok_or_else(|| replay_error("registry decision is missing its previous version"))?;
        match item.kind {
            SkillDecisionKind::Promoted => {
                let target_id = item
                    .target_version_id
                    .as_deref()
                    .ok_or_else(|| replay_error("promotion decision is missing its candidate"))?;
                let baseline = version_by_id(&versions, from)?;
                let candidate = version_by_id(&versions, target_id)?;
                if current != from
                    || candidate.parent_version_id.as_deref() != Some(from)
                    || statuses.get(from) != Some(&SkillVersionStatus::Accepted)
                    || statuses.get(target_id) != Some(&SkillVersionStatus::Candidate)
                    || item.target_content_hash != Some(candidate.content_hash.clone())
                {
                    return Err(replay_error(
                        "promotion does not follow the current candidate lineage",
                    ));
                }
                let evaluation = item.evaluation.as_ref().ok_or_else(|| {
                    replay_error("promotion decision is missing independent evaluation")
                })?;
                if !evaluation.gate_failures.is_empty() {
                    return Err(replay_error("failed evaluation was promoted"));
                }
                evaluation.verify_against(Some(baseline), candidate)?;
                statuses.insert(from.to_owned(), SkillVersionStatus::Superseded);
                statuses.insert(target_id.to_owned(), SkillVersionStatus::Accepted);
                current = target_id.to_owned();
                validate_replay_experiment(store, item, ExperimentState::Promoted)?;
            }
            SkillDecisionKind::Rejected => {
                let baseline = version_by_id(&versions, from)?;
                if !matches!(
                    baseline.status,
                    SkillVersionStatus::Accepted | SkillVersionStatus::Superseded
                ) {
                    return Err(replay_error("rejection baseline was never accepted"));
                }
                if let Some(evaluation) = &item.evaluation {
                    let candidate_id = item.target_version_id.as_deref().ok_or_else(|| {
                        replay_error("evaluation rejection is missing its candidate")
                    })?;
                    let candidate = version_by_id(&versions, candidate_id)?;
                    evaluation.verify_against(Some(baseline), candidate)?;
                    if !evaluation.gate_failures.contains(&item.reason_code) {
                        return Err(replay_error(
                            "rejection reason is absent from evaluation gates",
                        ));
                    }
                }
                if let Some(target_id) = &item.target_version_id {
                    let candidate = version_by_id(&versions, target_id)?;
                    if item.target_content_hash != Some(candidate.content_hash.clone()) {
                        return Err(replay_error(
                            "rejection candidate hash does not match content",
                        ));
                    }
                    if statuses.get(target_id) == Some(&SkillVersionStatus::Candidate) {
                        statuses.insert(target_id.clone(), SkillVersionStatus::Rejected);
                    }
                }
                validate_replay_experiment(store, item, ExperimentState::Rejected)?;
            }
            SkillDecisionKind::RolledBack => {
                let target_id = item
                    .target_version_id
                    .as_deref()
                    .ok_or_else(|| replay_error("rollback decision is missing its target"))?;
                let target = version_by_id(&versions, target_id)?;
                if current != from
                    || statuses.get(from) != Some(&SkillVersionStatus::Accepted)
                    || statuses.get(target_id) != Some(&SkillVersionStatus::Superseded)
                    || item.target_content_hash != Some(target.content_hash.clone())
                {
                    return Err(replay_error(
                        "rollback does not match prior accepted history",
                    ));
                }
                statuses.insert(from.to_owned(), SkillVersionStatus::Superseded);
                statuses.insert(target_id.to_owned(), SkillVersionStatus::Accepted);
                current = target_id.to_owned();
            }
        }
    }
    if current != skill.current_version_id
        || versions
            .iter()
            .any(|version| statuses.get(&version.version_id) != Some(&version.status))
    {
        return Err(replay_error(
            "replayed registry decisions do not match current projections",
        ));
    }
    Ok(decision)
}

fn version_by_id<'a>(
    versions: &'a [SkillVersion],
    version_id: &str,
) -> DomainResult<&'a SkillVersion> {
    versions
        .iter()
        .find(|version| version.version_id == version_id)
        .ok_or_else(|| {
            replay_error(&format!(
                "unknown version in decision lineage: {version_id}"
            ))
        })
}

fn validate_replay_experiment(
    store: &Store,
    decision: &SkillDecision,
    expected_state: ExperimentState,
) -> DomainResult<()> {
    let experiment_id = decision
        .experiment_id
        .as_deref()
        .ok_or_else(|| replay_error("experiment decision is missing its experiment identity"))?;
    let experiment = store
        .experiment(experiment_id)
        .map_err(map_storage)?
        .ok_or_else(|| replay_error("experiment decision has no experiment projection"))?;
    if experiment.state != expected_state || experiment.evaluation != decision.evaluation {
        return Err(replay_error(
            "experiment projection does not match its decision and evaluation",
        ));
    }
    Ok(())
}

fn replay_error(message: &str) -> DomainError {
    DomainError::new(ErrorCode::EvidenceImmutable, message)
}

fn current_version(store: &Store, skill_id: &str) -> DomainResult<SkillVersion> {
    let skill = store
        .skill(skill_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("Skill", skill_id))?;
    store
        .skill_version(&skill.current_version_id)
        .map_err(map_storage)?
        .ok_or_else(|| not_found("SkillVersion", &skill.current_version_id))
}

fn decision_id(kind: &str, parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    for part in parts {
        hasher.update([0]);
        hasher.update(part.as_bytes());
    }
    format!(
        "decision-{}-{}",
        kind,
        format!("{:x}", hasher.finalize())[..16].to_owned()
    )
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn not_found(entity: &str, id: &str) -> DomainError {
    DomainError::new(ErrorCode::NotFound, format!("unknown {entity}: {id}"))
}

fn map_storage(error: StorageError) -> DomainError {
    if let StorageError::Domain(error) = error {
        error
    } else {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            format!("skill registry storage failed: {error}"),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn crate_compiles() {}
}
