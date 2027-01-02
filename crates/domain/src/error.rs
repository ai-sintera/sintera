use std::fmt;

use serde::{Deserialize, Serialize};

/// Stable, machine-readable failures shared by domain and storage boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidTransition,
    DependencyCycle,
    DuplicateTaskKey,
    SchemaVersionUnsupported,
    ContractValidationFailed,
    NotFound,
    PolicyDenied,
    LeaseLost,
    RecoveryBudgetExhausted,
    CandidateRevisionMismatch,
    EvidenceImmutable,
    ProcessTimeout,
    Cancelled,
    ExecutionFailed,
    PromotionGateFailed,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidTransition => "invalid_transition",
            Self::DependencyCycle => "dependency_cycle",
            Self::DuplicateTaskKey => "duplicate_task_key",
            Self::SchemaVersionUnsupported => "schema_version_unsupported",
            Self::ContractValidationFailed => "contract_validation_failed",
            Self::NotFound => "not_found",
            Self::PolicyDenied => "policy_denied",
            Self::LeaseLost => "lease_lost",
            Self::RecoveryBudgetExhausted => "recovery_budget_exhausted",
            Self::CandidateRevisionMismatch => "candidate_revision_mismatch",
            Self::EvidenceImmutable => "evidence_immutable",
            Self::ProcessTimeout => "process_timeout",
            Self::Cancelled => "cancelled",
            Self::ExecutionFailed => "execution_failed",
            Self::PromotionGateFailed => "promotion_gate_failed",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainError {
    code: ErrorCode,
    message: String,
}

impl DomainError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub const fn code(&self) -> ErrorCode {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub(crate) fn invalid_transition(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidTransition, message)
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ContractValidationFailed, message)
    }
}

impl fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for DomainError {}

pub type DomainResult<T> = Result<T, DomainError>;

pub(crate) fn require_nonempty(value: &str, field: &str) -> DomainResult<()> {
    if value.trim().is_empty() {
        return Err(DomainError::validation(format!(
            "{field} must be a nonempty string"
        )));
    }
    Ok(())
}

pub(crate) fn require_lowercase_hex(value: &str, length: usize, field: &str) -> DomainResult<()> {
    if value.len() != length
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(DomainError::validation(format!(
            "{field} must contain exactly {length} lowercase hexadecimal characters"
        )));
    }
    Ok(())
}

pub(crate) fn validate_revision(value: &str, field: &str) -> DomainResult<()> {
    require_lowercase_hex(value, 40, field)
}
