use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sintera_domain::OffsetDateTime;

use crate::{ErrorCode, GatewayResult, ModelError};

pub const CONTRACT_VERSION: &str = "1.0";
pub const OPENAI_PROVIDER: &str = "openai";
pub const OPENAI_PROTOCOL: &str = "openai_responses_v1";
pub const OPENAI_ENDPOINT: &str = "https://api.openai.com/v1/responses";
pub const OPENAI_ORIGIN: &str = "https://api.openai.com";
pub const OPENAI_CREDENTIAL_REFERENCE: &str = "env:OPENAI_API_KEY";

fn nonempty(value: &str, field: &str) -> GatewayResult<()> {
    if value.trim().is_empty() {
        return Err(ModelError::validation(format!("{field} must be nonempty")));
    }
    Ok(())
}

fn lowercase_hex(value: &str, length: usize, field: &str) -> GatewayResult<()> {
    if value.len() != length
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(ModelError::validation(format!(
            "{field} must contain {length} lowercase hexadecimal characters"
        )));
    }
    Ok(())
}

fn revision(value: &str, field: &str) -> GatewayResult<()> {
    lowercase_hex(value, 40, field)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    encoded
}

/// SHA-256 over the canonical JSON representation used by all version 1.0 model contracts.
/// Contract numbers are integers; arbitrary schema numbers are rejected during schema preflight.
pub fn canonical_hash<T: Serialize>(value: &T, hash_field: &str) -> GatewayResult<String> {
    let mut value = serde_json::to_value(value)
        .map_err(|_| ModelError::validation("contract value cannot be converted to JSON"))?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| ModelError::validation("contract value must be a JSON object"))?;
    object
        .remove(hash_field)
        .ok_or_else(|| ModelError::validation("contract hash field is missing"))?;
    let canonical = serde_json::to_vec(&value)
        .map_err(|_| ModelError::validation("contract value cannot be canonically serialized"))?;
    Ok(encode_hex(&Sha256::digest(canonical)))
}

fn verify_hash<T: Serialize>(value: &T, actual: &str, field: &str) -> GatewayResult<()> {
    lowercase_hex(actual, 64, field)?;
    let expected = canonical_hash(value, field)?;
    if expected != actual {
        return Err(ModelError::validation(format!(
            "{field} does not match the canonical contract content"
        )));
    }
    Ok(())
}

fn parse_contract<T: DeserializeOwned>(
    input: &str,
    required: &[&str],
    name: &str,
) -> GatewayResult<T> {
    let value: Value = serde_json::from_str(input)
        .map_err(|_| ModelError::validation(format!("{name} is not valid JSON")))?;
    if value.get("schema_version").and_then(Value::as_str) != Some(CONTRACT_VERSION) {
        return Err(ModelError::new(
            ErrorCode::ContractVersionUnsupported,
            format!("{name} requires exact schema version 1.0"),
        ));
    }
    let object = value
        .as_object()
        .ok_or_else(|| ModelError::validation(format!("{name} must be a JSON object")))?;
    if required.iter().any(|field| !object.contains_key(*field)) {
        return Err(ModelError::validation(format!(
            "{name} is missing a required field, including required nullable fields"
        )));
    }
    serde_json::from_value(value)
        .map_err(|_| ModelError::validation(format!("{name} does not match its exact contract")))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelCapabilities {
    pub streaming: bool,
    pub structured_output: bool,
    pub native_tool_calling: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceProfile {
    pub id: String,
    pub currency: String,
    pub input_micro_usd_per_million: u64,
    pub output_micro_usd_per_million: u64,
    pub source_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderProfile {
    pub schema_version: String,
    pub id: String,
    pub provider: String,
    pub protocol: String,
    pub endpoint: String,
    pub model: String,
    pub capabilities: ModelCapabilities,
    pub max_context_tokens: u64,
    pub max_output_tokens: u64,
    pub price: Option<PriceProfile>,
    pub content_hash: String,
}

impl ProviderProfile {
    pub fn seal(mut self) -> GatewayResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn from_json(input: &str) -> GatewayResult<Self> {
        let profile: Self = parse_contract(
            input,
            &[
                "schema_version",
                "id",
                "provider",
                "protocol",
                "endpoint",
                "model",
                "capabilities",
                "max_context_tokens",
                "max_output_tokens",
                "price",
                "content_hash",
            ],
            "provider-profile.v1",
        )?;
        profile.validate()?;
        Ok(profile)
    }

    pub fn validate(&self) -> GatewayResult<()> {
        if self.schema_version != CONTRACT_VERSION {
            return Err(ModelError::new(
                ErrorCode::ContractVersionUnsupported,
                "provider profile requires exact schema version 1.0",
            ));
        }
        nonempty(&self.id, "ProviderProfile.id")?;
        let mut id_bytes = self.id.bytes();
        if !id_bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            || !id_bytes
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(ModelError::validation(
                "ProviderProfile.id has an invalid format",
            ));
        }
        if self.provider != OPENAI_PROVIDER
            || self.protocol != OPENAI_PROTOCOL
            || self.endpoint != OPENAI_ENDPOINT
        {
            return Err(ModelError::new(
                ErrorCode::CapabilityUnsupported,
                "provider profile is not the reviewed OpenAI Responses profile",
            ));
        }
        nonempty(&self.model, "ProviderProfile.model")?;
        if self.model.len() > 200 || self.max_context_tokens == 0 || self.max_output_tokens == 0 {
            return Err(ModelError::validation(
                "ProviderProfile model or token limits are invalid",
            ));
        }
        if let Some(price) = &self.price {
            nonempty(&price.id, "ProviderProfile.price.id")?;
            if price.currency != "USD" {
                return Err(ModelError::validation(
                    "ProviderProfile.price.currency must be USD",
                ));
            }
            lowercase_hex(&price.source_hash, 64, "ProviderProfile.price.source_hash")?;
        }
        verify_hash(self, &self.content_hash, "content_hash")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluatorPackReference {
    pub id: String,
    pub version: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub max_provider_calls: u64,
    pub max_input_tokens: u64,
    pub max_output_tokens: u64,
    pub max_elapsed_seconds: u64,
    pub max_cost_micro_usd: Option<u64>,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepairBudget {
    pub max_attempts: u64,
    pub max_no_progress: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetentionPolicy {
    pub preserve_candidates: bool,
    pub preserve_evidence: bool,
    pub disposable_worktree: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunConfiguration {
    pub schema_version: String,
    pub id: String,
    pub run_id: String,
    pub mode: String,
    pub provider_profile_id: String,
    pub provider_profile_hash: String,
    pub credential_reference: String,
    pub evaluator_packs: Vec<EvaluatorPackReference>,
    pub execution_policy_hash: String,
    pub disclosure_grant_hash: String,
    pub budgets: Budget,
    pub repair: RepairBudget,
    pub retention: RetentionPolicy,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub content_hash: String,
}

impl RunConfiguration {
    pub fn seal(mut self) -> GatewayResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn from_json(input: &str) -> GatewayResult<Self> {
        let configuration: Self = parse_contract(
            input,
            &[
                "schema_version",
                "id",
                "run_id",
                "mode",
                "provider_profile_id",
                "provider_profile_hash",
                "credential_reference",
                "evaluator_packs",
                "execution_policy_hash",
                "disclosure_grant_hash",
                "budgets",
                "repair",
                "retention",
                "created_at",
                "content_hash",
            ],
            "run-configuration.v1",
        )?;
        configuration.validate()?;
        Ok(configuration)
    }

    pub fn validate(&self) -> GatewayResult<()> {
        if self.schema_version != CONTRACT_VERSION {
            return Err(ModelError::new(
                ErrorCode::ContractVersionUnsupported,
                "run configuration requires exact schema version 1.0",
            ));
        }
        for (field, value) in [
            ("RunConfiguration.id", &self.id),
            ("RunConfiguration.run_id", &self.run_id),
            (
                "RunConfiguration.provider_profile_id",
                &self.provider_profile_id,
            ),
        ] {
            nonempty(value, field)?;
        }
        if self.mode != "real" || self.credential_reference != OPENAI_CREDENTIAL_REFERENCE {
            return Err(ModelError::new(
                ErrorCode::ProviderNotConfigured,
                "real mode requires the reviewed OpenAI credential reference",
            ));
        }
        lowercase_hex(&self.provider_profile_hash, 64, "provider_profile_hash")?;
        lowercase_hex(&self.execution_policy_hash, 64, "execution_policy_hash")?;
        lowercase_hex(&self.disclosure_grant_hash, 64, "disclosure_grant_hash")?;
        if self.evaluator_packs.is_empty() {
            return Err(ModelError::validation(
                "at least one evaluator pack must be pinned",
            ));
        }
        for pack in &self.evaluator_packs {
            nonempty(&pack.id, "EvaluatorPackReference.id")?;
            nonempty(&pack.version, "EvaluatorPackReference.version")?;
            lowercase_hex(
                &pack.content_hash,
                64,
                "EvaluatorPackReference.content_hash",
            )?;
        }
        let budgets = &self.budgets;
        if budgets.max_provider_calls == 0
            || budgets.max_input_tokens == 0
            || budgets.max_output_tokens == 0
            || budgets.max_elapsed_seconds == 0
            || budgets.max_cost_micro_usd == Some(0)
            || budgets.currency != "USD"
        {
            return Err(ModelError::validation(
                "run budgets must be positive USD limits",
            ));
        }
        if !self.retention.preserve_candidates || !self.retention.preserve_evidence {
            return Err(ModelError::validation(
                "candidate and evidence preservation is mandatory",
            ));
        }
        verify_hash(self, &self.content_hash, "content_hash")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisclosureGrant {
    pub schema_version: String,
    pub id: String,
    pub operator: String,
    pub provider_origin: String,
    pub brief_allowed: bool,
    pub allowed_paths: Vec<String>,
    pub allowed_data_categories: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub content_hash: String,
}

impl DisclosureGrant {
    pub fn seal(mut self) -> GatewayResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn from_json(input: &str) -> GatewayResult<Self> {
        let grant: Self = parse_contract(
            input,
            &[
                "schema_version",
                "id",
                "operator",
                "provider_origin",
                "brief_allowed",
                "allowed_paths",
                "allowed_data_categories",
                "created_at",
                "expires_at",
                "content_hash",
            ],
            "disclosure-grant.v1",
        )?;
        grant.validate()?;
        Ok(grant)
    }

    pub fn validate(&self) -> GatewayResult<()> {
        if self.schema_version != CONTRACT_VERSION {
            return Err(ModelError::new(
                ErrorCode::ContractVersionUnsupported,
                "disclosure grant requires exact schema version 1.0",
            ));
        }
        nonempty(&self.id, "DisclosureGrant.id")?;
        if self.operator != "local-operator" || self.provider_origin != OPENAI_ORIGIN {
            return Err(ModelError::new(
                ErrorCode::DisclosureDenied,
                "disclosure grant does not name the local operator and fixed OpenAI origin",
            ));
        }
        if self.expires_at <= self.created_at
            || (!self.brief_allowed
                && self.allowed_paths.is_empty()
                && self.allowed_data_categories.is_empty())
        {
            return Err(ModelError::validation(
                "disclosure grant is empty or has reversed expiry",
            ));
        }
        for path in &self.allowed_paths {
            validate_relative_path(path)?;
        }
        let mut paths = self.allowed_paths.clone();
        paths.sort();
        paths.dedup();
        if paths.len() != self.allowed_paths.len() {
            return Err(ModelError::validation("disclosure paths must be unique"));
        }
        const CATEGORIES: &[&str] = &[
            "source",
            "tests",
            "documentation",
            "diffs",
            "tool_output",
            "reviewer_feedback",
        ];
        let mut categories = self.allowed_data_categories.clone();
        categories.sort();
        categories.dedup();
        if categories.len() != self.allowed_data_categories.len()
            || categories
                .iter()
                .any(|category| !CATEGORIES.contains(&category.as_str()))
        {
            return Err(ModelError::validation(
                "disclosure data categories are invalid or repeated",
            ));
        }
        verify_hash(self, &self.content_hash, "content_hash")
    }

    pub fn is_expired(&self, at: OffsetDateTime) -> bool {
        at >= self.expires_at
    }
}

pub fn validate_relative_path(path: &str) -> GatewayResult<()> {
    if path.is_empty()
        || path.len() > 512
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains('\0')
        || path.split('/').any(|component| {
            component.is_empty() && !path.ends_with('/')
                || matches!(component, "." | "..")
                || component.eq_ignore_ascii_case(".git")
                || component.eq_ignore_ascii_case(".env")
                || component.to_ascii_lowercase().starts_with(".env.")
                || component.eq_ignore_ascii_case("credentials.json")
        })
    {
        return Err(ModelError::new(
            ErrorCode::DisclosureDenied,
            "disclosure path is absolute, traversing, duplicated, or names a protected file",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesystemPolicy {
    pub read_roots: Vec<String>,
    pub write_roots: Vec<String>,
    pub denied_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandPolicy {
    pub id: String,
    pub executable: String,
    pub executable_sha256: String,
    pub fixed_arguments: Vec<String>,
    pub argument_schema: Value,
    pub environment: BTreeMap<String, String>,
    pub timeout_seconds: u64,
    pub max_output_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkDefault {
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkPolicy {
    pub default: NetworkDefault,
    pub provider_origins: Vec<String>,
    pub allow_tools: bool,
    pub allow_evaluators: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalPolicy {
    pub required_for: Vec<String>,
    pub max_lifetime_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLimits {
    pub max_file_bytes: u64,
    pub max_tool_output_bytes: u64,
    pub max_tool_calls: u64,
    pub max_command_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionPolicy {
    pub schema_version: String,
    pub id: String,
    pub version: String,
    pub filesystem: FilesystemPolicy,
    pub commands: Vec<CommandPolicy>,
    pub network: NetworkPolicy,
    pub approvals: ApprovalPolicy,
    pub limits: ResourceLimits,
    pub retention: RetentionPolicy,
    pub content_hash: String,
}

impl ExecutionPolicy {
    pub fn seal(mut self) -> GatewayResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn from_json(input: &str) -> GatewayResult<Self> {
        let policy: Self = parse_contract(
            input,
            &[
                "schema_version",
                "id",
                "version",
                "filesystem",
                "commands",
                "network",
                "approvals",
                "limits",
                "retention",
                "content_hash",
            ],
            "execution-policy.v1",
        )?;
        policy.validate()?;
        Ok(policy)
    }

    pub fn validate(&self) -> GatewayResult<()> {
        if self.schema_version != CONTRACT_VERSION {
            return Err(ModelError::new(
                ErrorCode::ContractVersionUnsupported,
                "execution policy requires exact schema version 1.0",
            ));
        }
        nonempty(&self.id, "ExecutionPolicy.id")?;
        nonempty(&self.version, "ExecutionPolicy.version")?;
        if self.filesystem.read_roots.is_empty()
            || self.filesystem.denied_names.is_empty()
            || self.approvals.max_lifetime_seconds == 0
            || self.limits.max_file_bytes == 0
            || self.limits.max_tool_output_bytes == 0
            || self.limits.max_tool_calls == 0
            || self.limits.max_command_seconds == 0
        {
            return Err(ModelError::validation(
                "execution policy limits are incomplete",
            ));
        }
        if self.network.provider_origins != [OPENAI_ORIGIN.to_owned()]
            || self.network.allow_tools
            || self.network.allow_evaluators
        {
            return Err(ModelError::new(
                ErrorCode::NetworkDenied,
                "network policy must deny tools/evaluators and permit only the fixed OpenAI origin",
            ));
        }
        for origin in &self.network.provider_origins {
            if origin != OPENAI_ORIGIN {
                return Err(ModelError::new(
                    ErrorCode::NetworkDenied,
                    "provider origin is not pinned",
                ));
            }
        }
        for command in &self.commands {
            nonempty(&command.id, "CommandPolicy.id")?;
            if !command.executable.starts_with('/') || command.executable.contains('\n') {
                return Err(ModelError::validation(
                    "command executable must be an absolute path",
                ));
            }
            lowercase_hex(
                &command.executable_sha256,
                64,
                "CommandPolicy.executable_sha256",
            )?;
            if command.timeout_seconds == 0 || command.max_output_bytes == 0 {
                return Err(ModelError::validation(
                    "command timeout/output bounds must be positive",
                ));
            }
        }
        verify_hash(self, &self.content_hash, "content_hash")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelRole {
    Planner,
    Worker,
    Reviewer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputSourceKind {
    OperatorInstruction,
    Brief,
    Repository,
    ToolResult,
    ReviewerFeedback,
    ModelOutput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputSource {
    pub kind: InputSourceKind,
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelInput {
    pub role: InputRole,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<CanonicalToolCall>>,
    pub source: InputSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolDefinition {
    pub name: String,
    pub contract_version: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructuredOutput {
    pub name: String,
    pub schema: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRequest {
    pub schema_version: String,
    pub request_id: String,
    pub run_id: String,
    pub task_id: String,
    pub session_id: String,
    pub generation: u64,
    pub attempt: u64,
    pub round: u64,
    pub role: ModelRole,
    pub provider_profile_hash: String,
    pub model: String,
    pub disclosure_grant_hash: String,
    pub policy_hash: String,
    pub base_revision: String,
    pub candidate_revision: Option<String>,
    pub input: Vec<ModelInput>,
    pub tools: Vec<ToolDefinition>,
    pub structured_output: Option<StructuredOutput>,
    pub max_output_tokens: u64,
    pub timeout_ms: u64,
    pub request_hash: String,
}

impl ModelRequest {
    pub fn seal(mut self) -> GatewayResult<Self> {
        self.request_hash = canonical_hash(&self, "request_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn from_json(input: &str) -> GatewayResult<Self> {
        let request: Self = parse_contract(
            input,
            &[
                "schema_version",
                "request_id",
                "run_id",
                "task_id",
                "session_id",
                "generation",
                "attempt",
                "round",
                "role",
                "provider_profile_hash",
                "model",
                "disclosure_grant_hash",
                "policy_hash",
                "base_revision",
                "candidate_revision",
                "input",
                "tools",
                "structured_output",
                "max_output_tokens",
                "timeout_ms",
                "request_hash",
            ],
            "model-request.v1",
        )?;
        request.validate()?;
        Ok(request)
    }

    pub fn validate(&self) -> GatewayResult<()> {
        validate_version(&self.schema_version, "model request")?;
        for (field, value) in [
            ("request_id", &self.request_id),
            ("run_id", &self.run_id),
            ("task_id", &self.task_id),
            ("session_id", &self.session_id),
            ("model", &self.model),
        ] {
            nonempty(value, field)?;
        }
        if self.generation == 0 || self.attempt == 0 || self.round == 0 {
            return Err(ModelError::validation(
                "model generation, attempt, and round start at one",
            ));
        }
        lowercase_hex(&self.provider_profile_hash, 64, "provider_profile_hash")?;
        lowercase_hex(&self.disclosure_grant_hash, 64, "disclosure_grant_hash")?;
        lowercase_hex(&self.policy_hash, 64, "policy_hash")?;
        revision(&self.base_revision, "base_revision")?;
        if let Some(candidate) = &self.candidate_revision {
            revision(candidate, "candidate_revision")?;
        }
        if self.input.is_empty() || self.input.len() > 64 {
            return Err(ModelError::validation(
                "model request must contain 1 to 64 input items",
            ));
        }
        let mut prior_calls = BTreeSet::new();
        let mut answered_calls = BTreeSet::new();
        for input in &self.input {
            if input.content.chars().count() > 262_144 {
                return Err(ModelError::new(
                    ErrorCode::OutputLimitExceeded,
                    "model input exceeds its character limit",
                ));
            }
            if let Some(path) = &input.source.path {
                validate_relative_path(path)?;
            }
            if input.source.kind == InputSourceKind::Repository && input.source.path.is_none() {
                return Err(ModelError::validation(
                    "repository input requires a relative path",
                ));
            }
            if input.source.kind == InputSourceKind::ModelOutput
                && input.role != InputRole::Assistant
            {
                return Err(ModelError::validation(
                    "model_output source is valid only for assistant input",
                ));
            }
            if (input.source.kind == InputSourceKind::ToolResult) != (input.role == InputRole::Tool)
            {
                return Err(ModelError::validation(
                    "tool_result source and tool role must be used together",
                ));
            }
            match input.role {
                InputRole::Assistant => {
                    if input.tool_call_id.is_some() {
                        return Err(ModelError::validation(
                            "assistant input cannot carry tool_call_id",
                        ));
                    }
                    if let Some(calls) = &input.tool_calls {
                        if calls.is_empty() {
                            return Err(ModelError::validation(
                                "assistant tool_calls must be omitted or nonempty",
                            ));
                        }
                        for call in calls {
                            validate_tool_name(&call.name)?;
                            nonempty(&call.call_id, "CanonicalToolCall.call_id")?;
                            if !call.arguments.is_object()
                                || !prior_calls.insert(call.call_id.clone())
                            {
                                return Err(ModelError::validation(
                                    "assistant tool call arguments or identity are invalid or repeated",
                                ));
                            }
                        }
                    }
                }
                InputRole::Tool => {
                    if input.tool_calls.is_some() {
                        return Err(ModelError::validation("tool input cannot carry tool_calls"));
                    }
                    let call_id = input.tool_call_id.as_deref().ok_or_else(|| {
                        ModelError::validation("tool input requires tool_call_id")
                    })?;
                    if !prior_calls.contains(call_id) || !answered_calls.insert(call_id.to_owned())
                    {
                        return Err(ModelError::validation(
                            "tool output must exactly once answer an earlier assistant call",
                        ));
                    }
                }
                InputRole::System | InputRole::User => {
                    if input.tool_call_id.is_some() || input.tool_calls.is_some() {
                        return Err(ModelError::validation(
                            "system/user input cannot carry function-call continuation fields",
                        ));
                    }
                }
            }
        }
        if prior_calls != answered_calls {
            return Err(ModelError::validation(
                "every continued assistant tool call requires exactly one matching tool output",
            ));
        }
        if self.tools.len() > 16 {
            return Err(ModelError::validation(
                "model request exceeds its tool limit",
            ));
        }
        for tool in &self.tools {
            validate_tool_name(&tool.name)?;
            if tool.contract_version != CONTRACT_VERSION || !tool.input_schema.is_object() {
                return Err(ModelError::new(
                    ErrorCode::ContractVersionUnsupported,
                    "tool definitions require contract 1.0 and an object schema",
                ));
            }
            crate::schema::preflight_schema(&tool.input_schema)?;
        }
        for input in &self.input {
            if let Some(calls) = &input.tool_calls {
                for call in calls {
                    let definition = self
                        .tools
                        .iter()
                        .find(|tool| tool.name == call.name)
                        .ok_or_else(|| {
                            ModelError::validation(
                                "continued call is not declared in request tools",
                            )
                        })?;
                    crate::schema::validate_instance(&definition.input_schema, &call.arguments)?;
                }
            }
        }
        if let Some(output) = &self.structured_output {
            nonempty(&output.name, "StructuredOutput.name")?;
            if !output.schema.is_object() {
                return Err(ModelError::validation(
                    "structured output schema must be an object",
                ));
            }
        }
        if self.max_output_tokens == 0 || self.timeout_ms == 0 {
            return Err(ModelError::validation(
                "model output and timeout limits must be positive",
            ));
        }
        verify_hash(self, &self.request_hash, "request_hash")
    }
}

fn validate_version(version: &str, name: &str) -> GatewayResult<()> {
    if version != CONTRACT_VERSION {
        return Err(ModelError::new(
            ErrorCode::ContractVersionUnsupported,
            format!("{name} requires exact schema version 1.0"),
        ));
    }
    Ok(())
}

fn validate_tool_name(name: &str) -> GatewayResult<()> {
    if name.is_empty()
        || !name
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(ModelError::validation(
            "tool name does not match the canonical pattern",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelEventType {
    Created,
    TextDelta,
    ToolCallDelta,
    ToolCallDone,
    Completed,
    Failed,
    Incomplete,
    Refused,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelEvent {
    pub schema_version: String,
    pub request_id: String,
    pub sequence: u64,
    #[serde(rename = "type")]
    pub event_type: ModelEventType,
    pub data: Value,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
}

impl ModelEvent {
    pub fn validate(&self) -> GatewayResult<()> {
        validate_version(&self.schema_version, "model event")?;
        nonempty(&self.request_id, "ModelEvent.request_id")?;
        if self.sequence == 0
            || !self.data.is_object()
            || self.data.as_object().is_none_or(|data| data.len() > 32)
        {
            return Err(ModelError::validation(
                "model event sequence or data violates its contract",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalToolCall {
    pub call_id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    Completed,
    ToolUse,
    MaxTokens,
    Refused,
    Incomplete,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageStatus {
    Complete,
    Partial,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelUsage {
    pub status: UsageStatus,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cost_micro_usd: Option<u64>,
    pub currency: Option<String>,
    pub unknown_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelResult {
    pub schema_version: String,
    pub request_id: String,
    pub provider: String,
    pub model: String,
    pub provider_response_id: Option<String>,
    pub stop_reason: StopReason,
    pub messages: Vec<AssistantMessage>,
    pub tool_calls: Vec<CanonicalToolCall>,
    pub structured_output: Option<Value>,
    pub usage: ModelUsage,
    pub latency_ms: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub finished_at: OffsetDateTime,
    pub content_hash: String,
}

impl ModelResult {
    pub fn seal(mut self) -> GatewayResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn from_json(input: &str) -> GatewayResult<Self> {
        let result: Self = parse_contract(
            input,
            &[
                "schema_version",
                "request_id",
                "provider",
                "model",
                "provider_response_id",
                "stop_reason",
                "messages",
                "tool_calls",
                "structured_output",
                "usage",
                "latency_ms",
                "started_at",
                "finished_at",
                "content_hash",
            ],
            "model-result.v1",
        )?;
        result.validate()?;
        Ok(result)
    }

    pub fn validate(&self) -> GatewayResult<()> {
        validate_version(&self.schema_version, "model result")?;
        for (field, value) in [
            ("ModelResult.request_id", &self.request_id),
            ("ModelResult.provider", &self.provider),
            ("ModelResult.model", &self.model),
        ] {
            nonempty(value, field)?;
        }
        if let Some(response_id) = &self.provider_response_id {
            nonempty(response_id, "ModelResult.provider_response_id")?;
        }
        if self.messages.len() > 64
            || self.tool_calls.len() > 16
            || self.finished_at < self.started_at
            || self.messages.iter().any(|message| {
                message.role != "assistant" || message.content.chars().count() > 262_144
            })
        {
            return Err(ModelError::validation(
                "model result messages, calls, or timestamps are invalid",
            ));
        }
        for call in &self.tool_calls {
            nonempty(&call.call_id, "CanonicalToolCall.call_id")?;
            validate_tool_name(&call.name)?;
            if !call.arguments.is_object() {
                return Err(ModelError::validation(
                    "canonical tool arguments must be an object",
                ));
            }
        }
        if self.stop_reason != StopReason::ToolUse && !self.tool_calls.is_empty() {
            return Err(ModelError::validation(
                "tool calls require a tool_use stop reason",
            ));
        }
        if self.stop_reason == StopReason::ToolUse && self.tool_calls.is_empty() {
            return Err(ModelError::validation(
                "tool_use requires at least one completed call",
            ));
        }
        if !matches!(
            self.stop_reason,
            StopReason::Completed | StopReason::ToolUse
        ) && (!self.tool_calls.is_empty() || self.structured_output.is_some())
        {
            return Err(ModelError::validation(
                "unsuccessful stops cannot contain executable output",
            ));
        }
        if let Some(output) = &self.structured_output
            && !output.is_object()
        {
            return Err(ModelError::validation(
                "structured output must be an object or null",
            ));
        }
        validate_usage(&self.usage)?;
        verify_hash(self, &self.content_hash, "content_hash")
    }
}

fn validate_usage(usage: &ModelUsage) -> GatewayResult<()> {
    match usage.status {
        UsageStatus::Complete if usage.input_tokens.is_none() || usage.output_tokens.is_none() => {
            return Err(ModelError::validation(
                "complete usage requires input and output tokens",
            ));
        }
        UsageStatus::Unknown if usage.input_tokens.is_some() || usage.output_tokens.is_some() => {
            return Err(ModelError::validation(
                "unknown usage cannot report token counts",
            ));
        }
        UsageStatus::Partial if usage.input_tokens.is_some() && usage.output_tokens.is_some() => {
            return Err(ModelError::validation(
                "partial usage must omit at least one token count",
            ));
        }
        _ => {}
    }
    if usage.cost_micro_usd.is_some() {
        if usage.currency.as_deref() != Some("USD") || usage.unknown_reason.is_some() {
            return Err(ModelError::validation(
                "priced usage requires USD and no unknown reason",
            ));
        }
    } else if usage.unknown_reason.is_none() {
        return Err(ModelError::validation(
            "unpriced usage requires an explicit unknown reason",
        ));
    }
    if let Some(currency) = &usage.currency
        && currency != "USD"
    {
        return Err(ModelError::validation(
            "model usage currency must be USD or null",
        ));
    }
    Ok(())
}
