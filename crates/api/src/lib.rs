//! Local operator API and application commands.

use std::fmt;
use std::path::PathBuf;

use sintera_coordinator::{Coordinator, Finalization, RealFinalization, VerificationRequest};
use sintera_domain::{DomainError, ErrorCode, OffsetDateTime};
pub use sintera_domain::{Run, RunState, SkillManifest};
use sintera_evaluator::{RealVerificationRequest, TrajectoryReferenceV2, TrustedEvaluator};
use sintera_runner::{
    ExecutionOutcome, IterativeExecutionConfig, IterativeExecutionOutcome, LocalExecutionConfig,
    Redactor, execute_deterministic, execute_iterative,
};

mod evaluator;
mod native_tools;
mod real_provider;

pub use evaluator::compose_real_evaluator_packs;
pub use sintera_evaluator::TrustedEvaluatorPack;

pub use native_tools::native_tool_definitions;

pub use real_provider::{
    LiveSmokeAuthorization, ProviderSelection, RealProviderDocuments, RealProviderSmokeRequest,
    compose_real_model_gateway, smoke_real_provider,
};

#[derive(Debug, Clone)]
pub struct ExecuteLocalRequest {
    pub repository: PathBuf,
    pub brief: String,
    pub wait: bool,
    pub provider: ProviderSelection,
}

#[derive(Debug)]
pub struct RunLocalOutcome {
    pub execution: ExecutionOutcome,
    pub finalization: Finalization,
}

#[derive(Debug)]
pub struct RealRunLocalOutcome {
    pub execution: IterativeExecutionOutcome,
    pub finalization: RealFinalization,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
}

impl ApiError {
    pub const fn exit_code(&self) -> i32 {
        match self.code {
            ErrorCode::NotFound => 2,
            ErrorCode::SchemaVersionUnsupported
            | ErrorCode::ContractValidationFailed
            | ErrorCode::PolicyDenied => 3,
            _ => 4,
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {}

impl From<DomainError> for ApiError {
    fn from(error: DomainError) -> Self {
        Self {
            code: error.code(),
            message: error.message().to_owned(),
        }
    }
}

impl ApiError {
    fn from_model(error: sintera_model_gateway::ModelError) -> Self {
        use sintera_model_gateway::ErrorCode as ModelErrorCode;
        let code = match error.code() {
            ModelErrorCode::Timeout
            | ModelErrorCode::Cancelled
            | ModelErrorCode::BudgetExhausted
            | ModelErrorCode::RecoveryUnresolved
            | ModelErrorCode::ExecutionFailed => ErrorCode::ExecutionFailed,
            _ => ErrorCode::PolicyDenied,
        };
        Self {
            code,
            message: format!("{}: {}", error.code(), error.message()),
        }
    }
}

pub fn execute(request: ExecuteLocalRequest) -> Result<ExecutionOutcome, ApiError> {
    if !matches!(request.provider, ProviderSelection::DeterministicFixture) {
        return Err(ApiError {
            code: ErrorCode::PolicyDenied,
            message: "provider_not_configured: execute accepts only the explicit deterministic fixture path".to_owned(),
        });
    }
    if !request.wait {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "T020 execute is synchronous and requires --wait".to_owned(),
        });
    }
    if request.brief.trim().is_empty() {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "execute brief must be nonempty".to_owned(),
        });
    }
    let redactor = Redactor::from_approved_environment()?;
    execute_deterministic(
        LocalExecutionConfig::new(request.repository, request.brief).with_redactor(redactor),
    )
    .map_err(Into::into)
}

/// Execute only the planner/worker/reviewer loop through explicit OpenAI composition. The returned
/// candidate remains `verifying`; `run_real` adds the independently selected trusted evaluator gate.
pub fn execute_real_iterative(
    repository: PathBuf,
    brief: String,
    documents: &RealProviderDocuments,
) -> Result<IterativeExecutionOutcome, ApiError> {
    if brief.trim().is_empty() {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "real execution brief must be nonempty".to_owned(),
        });
    }
    let redactor = Redactor::from_approved_environment()?;
    let mut gateway = compose_real_model_gateway(documents).map_err(ApiError::from_model)?;
    execute_iterative(
        IterativeExecutionConfig::new(
            repository,
            brief,
            documents.configuration.clone(),
            documents.disclosure_grant.clone(),
            documents.execution_policy.clone(),
        )
        .with_redactor(redactor),
        &mut gateway,
    )
    .map_err(ApiError::from_model)
}

/// Run real iterative execution and independently selected evaluator packs to a terminal decision.
/// Pack admission completes before provider construction, so invalid packs cannot cause provider spend.
pub fn run_real(request: ExecuteLocalRequest) -> Result<RealRunLocalOutcome, ApiError> {
    if request.brief.trim().is_empty() {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "run brief must be nonempty".to_owned(),
        });
    }
    let ProviderSelection::OpenAi { configuration } = &request.provider else {
        return Err(ApiError {
            code: ErrorCode::PolicyDenied,
            message: "provider_not_configured: run_real requires explicit OpenAI selection; use run for the deterministic fixture".into(),
        });
    };
    let documents = RealProviderDocuments::load(configuration).map_err(ApiError::from_model)?;
    let packs =
        compose_real_evaluator_packs(configuration, &request.repository, &documents.configuration)?;
    let execution = execute_real_iterative(request.repository, request.brief, &documents)?;
    let artifact_root = execution
        .artifact_paths
        .first()
        .and_then(|path| path.parent())
        .map(|path| path.to_path_buf())
        .ok_or_else(|| ApiError {
            code: ErrorCode::ExecutionFailed,
            message: "iterative execution returned no run artifact root".into(),
        })?;
    let verification = RealVerificationRequest {
        run: execution.run.clone(),
        worktree_path: execution.worktree_path.clone(),
        artifact_root,
        packs,
        execution_policy: documents.execution_policy.clone(),
        configuration_hash: documents.configuration.content_hash.clone(),
        provider_profile_hash: documents.profile.content_hash.clone(),
        disclosure_grant_hash: documents.disclosure_grant.content_hash.clone(),
        candidate: execution.candidate.clone(),
        review: execution.review.clone(),
        trajectories: execution
            .trajectories
            .iter()
            .map(|trajectory| TrajectoryReferenceV2 {
                id: trajectory.id.clone(),
                candidate_revision: trajectory.candidate_revision.clone(),
                content_hash: trajectory.content_hash.clone(),
            })
            .collect(),
        model_usage: execution.model_usage.clone(),
        artifacts: execution.artifacts.clone(),
        evaluated_at: OffsetDateTime::now_utc(),
    };
    let redactor = Redactor::from_approved_environment()?;
    let evaluator = TrustedEvaluator::new(&redactor);
    let mut coordinator = Coordinator::open(&execution.database_path)?;
    let finalization = coordinator.finalize_real_with(&evaluator, verification)?;
    Ok(RealRunLocalOutcome {
        execution,
        finalization,
    })
}

/// Run the deterministic local path through independent verification.
/// T030 has no background worker service, so both wait and non-wait invocation complete synchronously.
pub fn run(request: ExecuteLocalRequest) -> Result<RunLocalOutcome, ApiError> {
    if request.brief.trim().is_empty() {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "run brief must be nonempty".to_owned(),
        });
    }
    if matches!(&request.provider, ProviderSelection::OpenAi { .. }) {
        return Err(ApiError {
            code: ErrorCode::PolicyDenied,
            message:
                "provider_not_configured: real execution requires the explicit run_real composition"
                    .into(),
        });
    }
    let execution = execute(ExecuteLocalRequest {
        repository: request.repository,
        brief: request.brief,
        wait: true,
        provider: ProviderSelection::DeterministicFixture,
    })?;
    let artifact_root = execution
        .artifact_paths
        .first()
        .and_then(|path| path.parent())
        .map(|path| path.to_path_buf())
        .ok_or_else(|| ApiError {
            code: ErrorCode::ExecutionFailed,
            message: "execution returned no run artifact root".to_owned(),
        })?;
    let verification = VerificationRequest {
        run: execution.run.clone(),
        tasks: execution.tasks.clone(),
        sessions: execution.sessions.clone(),
        artifact_root,
        worktree_path: execution.worktree_path.clone(),
        evaluated_at: OffsetDateTime::now_utc(),
    };
    let mut coordinator = Coordinator::open(&execution.database_path)?;
    let finalization = coordinator.finalize(verification)?;
    Ok(RunLocalOutcome {
        execution,
        finalization,
    })
}

pub fn skill_promote(repository: PathBuf, experiment_id: &str) -> Result<SkillManifest, ApiError> {
    if experiment_id.trim().is_empty() {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "skill experiment identifier must be nonempty".to_owned(),
        });
    }
    let mut store = sintera_skills::open_registry(&repository)?;
    Ok(sintera_skills::promote_experiment(
        &mut store,
        experiment_id,
    )?)
}

pub fn skill_rollback(
    repository: PathBuf,
    skill_id: &str,
    target_version_id: &str,
) -> Result<SkillManifest, ApiError> {
    if skill_id.trim().is_empty() || target_version_id.trim().is_empty() {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "skill and rollback target identifiers must be nonempty".to_owned(),
        });
    }
    let mut store = sintera_skills::open_registry(&repository)?;
    sintera_skills::rollback_skill(&mut store, skill_id, target_version_id).map_err(|error| {
        if error.code() == ErrorCode::InvalidTransition {
            ApiError {
                code: ErrorCode::PolicyDenied,
                message: error.message().to_owned(),
            }
        } else {
            error.into()
        }
    })
}
