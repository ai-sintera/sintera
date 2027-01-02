use serde::{Deserialize, Serialize};
use serde_json::Value;
use sintera_domain::{
    DomainError, DomainResult, ErrorCode, OffsetDateTime, canonical_hash, require_lowercase_hex,
    verify_canonical_hash,
};

pub const TOOL_CONTRACT_VERSION: &str = "1.0";
pub const TOOL_NAMES: &[&str] = &[
    "list",
    "read",
    "search",
    "write",
    "patch",
    "git_inspect",
    "git_diff",
    "command",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SideEffect {
    ReadOnlyIdempotent,
    WorkspaceMutation,
    ExternalMutation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolSchema {
    pub schema_version: String,
    pub name: String,
    pub contract_version: String,
    pub description: String,
    pub input_schema: Value,
    pub output_schema: Value,
    pub side_effect: SideEffect,
    pub approval_required: bool,
    pub timeout_seconds: u64,
    pub max_output_bytes: u64,
    pub content_hash: String,
}

impl ToolSchema {
    pub fn seal(mut self) -> DomainResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != TOOL_CONTRACT_VERSION
            || self.contract_version != TOOL_CONTRACT_VERSION
        {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "tool schema requires exact version 1.0",
            ));
        }
        if !TOOL_NAMES.contains(&self.name.as_str())
            || self.description.is_empty()
            || self.description.len() > 4096
            || !self.input_schema.is_object()
            || !self.output_schema.is_object()
            || self.timeout_seconds == 0
            || self.max_output_bytes == 0
        {
            return Err(DomainError::validation(
                "tool schema identity, JSON schemas, or bounds are invalid",
            ));
        }
        verify_canonical_hash(self, &self.content_hash, "content_hash")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCall {
    pub schema_version: String,
    pub call_id: String,
    pub run_id: String,
    pub task_id: String,
    pub session_id: String,
    pub generation: u64,
    pub round: u64,
    pub candidate_revision: Option<String>,
    pub tool_name: String,
    pub tool_contract_version: String,
    pub arguments: Value,
    pub idempotency_key: String,
    pub request_hash: String,
}

impl ToolCall {
    pub fn seal(mut self) -> DomainResult<Self> {
        self.request_hash = canonical_hash(&self, "request_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn from_json(input: &str) -> DomainResult<Self> {
        let value: Value = serde_json::from_str(input)
            .map_err(|_| DomainError::validation("tool-call.v1 is not valid JSON"))?;
        if value.get("schema_version").and_then(Value::as_str) != Some(TOOL_CONTRACT_VERSION) {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "tool call requires exact schema version 1.0",
            ));
        }
        let object = value
            .as_object()
            .ok_or_else(|| DomainError::validation("tool call must be a JSON object"))?;
        const REQUIRED: &[&str] = &[
            "schema_version",
            "call_id",
            "run_id",
            "task_id",
            "session_id",
            "generation",
            "round",
            "candidate_revision",
            "tool_name",
            "tool_contract_version",
            "arguments",
            "idempotency_key",
            "request_hash",
        ];
        if REQUIRED.iter().any(|field| !object.contains_key(*field)) {
            return Err(DomainError::validation(
                "tool call is missing a required field, including nullable candidate_revision",
            ));
        }
        let call: Self = serde_json::from_value(value)
            .map_err(|_| DomainError::validation("tool call has an invalid exact shape"))?;
        call.validate()?;
        Ok(call)
    }

    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != TOOL_CONTRACT_VERSION
            || self.tool_contract_version != TOOL_CONTRACT_VERSION
        {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "tool call and tool contract require exact version 1.0",
            ));
        }
        for (field, value) in [
            ("call_id", &self.call_id),
            ("run_id", &self.run_id),
            ("task_id", &self.task_id),
            ("session_id", &self.session_id),
            ("idempotency_key", &self.idempotency_key),
        ] {
            if value.trim().is_empty() || value.len() > 200 {
                return Err(DomainError::validation(format!(
                    "ToolCall.{field} must be nonempty and bounded"
                )));
            }
        }
        if self.generation == 0
            || self.round == 0
            || !TOOL_NAMES.contains(&self.tool_name.as_str())
            || !self.arguments.is_object()
            || self
                .arguments
                .as_object()
                .is_some_and(|args| args.len() > 64)
            || serde_json::to_vec(&self.arguments)
                .map_err(|_| DomainError::validation("tool arguments cannot be serialized"))?
                .len()
                > 1024 * 1024
        {
            return Err(DomainError::validation(
                "tool name, generation, round, or argument bounds are invalid",
            ));
        }
        if let Some(candidate) = &self.candidate_revision {
            require_lowercase_hex(candidate, 40, "ToolCall.candidate_revision")?;
        }
        verify_canonical_hash(self, &self.request_hash, "request_hash")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyEffect {
    Allow,
    Deny,
}

impl PolicyEffect {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyDecision {
    pub effect: PolicyEffect,
    pub reason_code: String,
    pub policy_hash: String,
    pub approval_id: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub decided_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolResultStatus {
    Succeeded,
    Failed,
    Denied,
    Timeout,
    Cancelled,
    Unresolved,
}

impl ToolResultStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Denied => "denied",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Unresolved => "unresolved",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolArtifact {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolResult {
    pub schema_version: String,
    pub call_id: String,
    pub request_hash: String,
    pub policy_decision: PolicyDecision,
    pub status: ToolResultStatus,
    pub data: Value,
    pub diagnostics: String,
    pub artifacts: Vec<ToolArtifact>,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub finished_at: OffsetDateTime,
    pub content_hash: String,
}

impl ToolResult {
    pub fn seal(mut self) -> DomainResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != TOOL_CONTRACT_VERSION {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "tool result requires exact schema version 1.0",
            ));
        }
        require_lowercase_hex(&self.request_hash, 64, "ToolResult.request_hash")?;
        require_lowercase_hex(
            &self.policy_decision.policy_hash,
            64,
            "ToolResult.policy_decision.policy_hash",
        )?;
        if self.call_id.is_empty()
            || !valid_reason(&self.policy_decision.reason_code)
            || !self.data.is_object()
            || self.data.as_object().is_some_and(|data| data.len() > 128)
            || self.diagnostics.len() > 65_536
            || self.artifacts.len() > 128
            || self.finished_at < self.started_at
            || (self.policy_decision.effect == PolicyEffect::Deny)
                != (self.status == ToolResultStatus::Denied)
        {
            return Err(DomainError::validation(
                "tool result identity, reason, output, timing, or policy/status relation is invalid",
            ));
        }
        for artifact in &self.artifacts {
            if artifact.path.is_empty() || artifact.path.len() > 512 {
                return Err(DomainError::validation("tool artifact path is invalid"));
            }
            require_lowercase_hex(&artifact.sha256, 64, "ToolArtifact.sha256")?;
        }
        verify_canonical_hash(self, &self.content_hash, "content_hash")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Approved,
    Denied,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalGrant {
    pub schema_version: String,
    pub approval_id: String,
    pub decision: ApprovalDecision,
    pub tool_call_id: String,
    pub request_hash: String,
    pub run_id: String,
    pub session_id: String,
    pub generation: u64,
    pub candidate_revision: Option<String>,
    pub policy_hash: String,
    pub operator: String,
    pub nonce: String,
    #[serde(with = "time::serde::rfc3339")]
    pub decided_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub grant_hash: String,
}

impl ApprovalGrant {
    pub fn seal(mut self) -> DomainResult<Self> {
        self.grant_hash = canonical_hash(&self, "grant_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != TOOL_CONTRACT_VERSION {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "approval grant requires exact schema version 1.0",
            ));
        }
        require_lowercase_hex(&self.request_hash, 64, "ApprovalGrant.request_hash")?;
        require_lowercase_hex(&self.policy_hash, 64, "ApprovalGrant.policy_hash")?;
        if let Some(candidate) = &self.candidate_revision {
            require_lowercase_hex(candidate, 40, "ApprovalGrant.candidate_revision")?;
        }
        if self.approval_id.trim().is_empty()
            || self.approval_id.len() > 200
            || self.tool_call_id.trim().is_empty()
            || self.run_id.trim().is_empty()
            || self.session_id.trim().is_empty()
            || self.generation == 0
            || self.operator != "local-operator"
            || !(16..=200).contains(&self.nonce.len())
            || self.expires_at <= self.decided_at
        {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "approval identity, operator, nonce, generation, or expiry is invalid",
            ));
        }
        verify_canonical_hash(self, &self.grant_hash, "grant_hash")
    }
}

fn valid_reason(reason: &str) -> bool {
    let mut bytes = reason.bytes();
    bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        && reason.len() <= 128
}
