use std::fmt;

use serde::{Deserialize, Serialize};

/// Stable model-boundary failures. Messages never contain provider response bodies or credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    ProviderNotConfigured,
    CapabilityUnsupported,
    ContractVersionUnsupported,
    ContractValidationFailed,
    DisclosureDenied,
    CredentialBoundaryViolation,
    NetworkDenied,
    OutputLimitExceeded,
    Timeout,
    Cancelled,
    BudgetExhausted,
    RecoveryUnresolved,
    LiveEvaluationUnauthorized,
    ExecutionFailed,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProviderNotConfigured => "provider_not_configured",
            Self::CapabilityUnsupported => "capability_unsupported",
            Self::ContractVersionUnsupported => "contract_version_unsupported",
            Self::ContractValidationFailed => "contract_validation_failed",
            Self::DisclosureDenied => "disclosure_denied",
            Self::CredentialBoundaryViolation => "credential_boundary_violation",
            Self::NetworkDenied => "network_denied",
            Self::OutputLimitExceeded => "output_limit_exceeded",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::BudgetExhausted => "budget_exhausted",
            Self::RecoveryUnresolved => "recovery_unresolved",
            Self::LiveEvaluationUnauthorized => "live_evaluation_unauthorized",
            Self::ExecutionFailed => "execution_failed",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelError {
    code: ErrorCode,
    message: String,
}

impl ModelError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
        .sanitized()
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ContractValidationFailed, message)
    }

    pub const fn code(&self) -> ErrorCode {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    fn sanitized(mut self) -> Self {
        if self.message.len() > 2048 {
            self.message.truncate(2048);
            self.message.push_str("...");
        }
        self
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ModelError {}

impl From<sintera_domain::DomainError> for ModelError {
    fn from(error: sintera_domain::DomainError) -> Self {
        let code = match error.code() {
            sintera_domain::ErrorCode::SchemaVersionUnsupported => {
                ErrorCode::ContractVersionUnsupported
            }
            sintera_domain::ErrorCode::ProcessTimeout => ErrorCode::Timeout,
            sintera_domain::ErrorCode::PolicyDenied => ErrorCode::NetworkDenied,
            _ => ErrorCode::ContractValidationFailed,
        };
        Self::new(code, error.message())
    }
}

pub type GatewayResult<T> = Result<T, ModelError>;

/// Distinguishes a provably unsent request from an outcome that may already have spent money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransmissionPhase {
    BeforeTransmission,
    Ambiguous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError {
    pub error: ModelError,
    pub phase: TransmissionPhase,
}

impl ProviderError {
    pub const fn new(error: ModelError, phase: TransmissionPhase) -> Self {
        Self { error, phase }
    }

    pub const fn before_transmission(error: ModelError) -> Self {
        Self::new(error, TransmissionPhase::BeforeTransmission)
    }

    pub const fn ambiguous(error: ModelError) -> Self {
        Self::new(error, TransmissionPhase::Ambiguous)
    }
}
