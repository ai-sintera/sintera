//! Local operator API and application commands.

use std::fmt;
use std::path::PathBuf;

use sintera_coordinator::{Coordinator, Finalization, VerificationRequest};
pub use sintera_domain::RunState;
use sintera_domain::{DomainError, ErrorCode, OffsetDateTime};
use sintera_runner::{ExecutionOutcome, LocalExecutionConfig, Redactor, execute_deterministic};

#[derive(Debug, Clone)]
pub struct ExecuteLocalRequest {
    pub repository: PathBuf,
    pub brief: String,
    pub wait: bool,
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

pub fn execute(request: ExecuteLocalRequest) -> Result<ExecutionOutcome, ApiError> {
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

/// Run the deterministic local path through independent verification.
/// T030 has no background worker service, so both wait and non-wait invocation complete synchronously.
pub fn run(request: ExecuteLocalRequest) -> Result<RunLocalOutcome, ApiError> {
    if request.brief.trim().is_empty() {
        return Err(ApiError {
            code: ErrorCode::ContractValidationFailed,
            message: "run brief must be nonempty".to_owned(),
        });
    }
    let execution = execute(ExecuteLocalRequest {
        repository: request.repository,
        brief: request.brief,
        wait: true,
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
