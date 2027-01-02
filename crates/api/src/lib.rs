//! Local operator API and application commands.

use std::fmt;
use std::path::PathBuf;

use sintera_coordinator::{Coordinator, Finalization, VerificationRequest};
use sintera_domain::{DomainError, ErrorCode, OffsetDateTime};
pub use sintera_domain::{RunState, SkillManifest};
use sintera_runner::{
    ExecutionOutcome, IterativeExecutionConfig, IterativeExecutionOutcome, LocalExecutionConfig,
    Redactor, execute_deterministic, execute_iterative,
};

mod native_tools;
mod real_provider;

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

/// Execute the real planner/worker/reviewer loop through explicit OpenAI composition. The returned
/// candidate is still `verifying`: trusted evaluator packs and terminal success evidence land in #31.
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

/// Run the deterministic local path through independent verification.
/// T030 has no background worker service, so both wait and non-wait invocation complete synchronously.
pub fn run(request: ExecuteLocalRequest) -> Result<RunLocalOutcome, ApiError> {
    if request.brief.trim().is_empty() {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "run brief must be nonempty".to_owned(),
        });
    }
    if let ProviderSelection::OpenAi { configuration } = &request.provider {
        let documents = RealProviderDocuments::load(configuration).map_err(ApiError::from_model)?;
        let execution = execute_real_iterative(request.repository, request.brief, &documents)?;
        let candidate = execution.run.candidate_revision.clone().unwrap_or_default();
        let artifact_root = execution
            .artifact_paths
            .first()
            .and_then(|path| path.parent())
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "the run artifact directory".to_owned());
        return Err(ApiError {
            code: ErrorCode::ExecutionFailed,
            message: format!(
                "execution_failed: iterative candidate {candidate} and independent review are preserved in {artifact_root}; trusted evaluator finalization remains issue #31"
            ),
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
