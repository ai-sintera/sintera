//! Local operator API and application commands.

use std::fmt;
use std::path::PathBuf;

use sintera_domain::{DomainError, ErrorCode};
use sintera_runner::{ExecutionOutcome, LocalExecutionConfig, Redactor, execute_deterministic};

#[derive(Debug, Clone)]
pub struct ExecuteLocalRequest {
    pub repository: PathBuf,
    pub brief: String,
    pub wait: bool,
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
