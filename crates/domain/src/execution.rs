use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::contract::{canonical_hash, require_lowercase_hex, verify_canonical_hash};
use crate::{DomainError, DomainResult, ErrorCode};

pub const EXECUTION_CONTRACT_VERSION: &str = "1.0";
pub const REVIEWED_PROVIDER_ORIGIN: &str = "https://api.openai.com";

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetentionPolicy {
    pub preserve_candidates: bool,
    pub preserve_evidence: bool,
    pub disposable_worktree: bool,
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
    pub fn seal(mut self) -> DomainResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate()?;
        Ok(self)
    }

    pub fn from_json(input: &str) -> DomainResult<Self> {
        let value: Value = serde_json::from_str(input)
            .map_err(|_| DomainError::validation("execution-policy.v1 is not valid JSON"))?;
        if value.get("schema_version").and_then(Value::as_str) != Some(EXECUTION_CONTRACT_VERSION) {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "execution policy requires exact schema version 1.0",
            ));
        }
        let object = value
            .as_object()
            .ok_or_else(|| DomainError::validation("execution policy must be a JSON object"))?;
        const REQUIRED: &[&str] = &[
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
        ];
        if REQUIRED.iter().any(|field| !object.contains_key(*field)) {
            return Err(DomainError::validation(
                "execution policy is missing a required field",
            ));
        }
        let policy: Self = serde_json::from_value(value)
            .map_err(|_| DomainError::validation("execution policy has an invalid exact shape"))?;
        policy.validate()?;
        Ok(policy)
    }

    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != EXECUTION_CONTRACT_VERSION {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "execution policy requires exact schema version 1.0",
            ));
        }
        validate_identifier(&self.id, "ExecutionPolicy.id")?;
        let version = self.version.split('.').collect::<Vec<_>>();
        if version.len() != 3
            || version
                .iter()
                .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return Err(DomainError::validation(
                "ExecutionPolicy.version must be a semantic three-part version",
            ));
        }
        if self.filesystem.read_roots.is_empty()
            || self.filesystem.denied_names.is_empty()
            || self.approvals.max_lifetime_seconds == 0
            || self.limits.max_file_bytes == 0
            || self.limits.max_tool_output_bytes == 0
            || self.limits.max_tool_calls == 0
            || self.limits.max_command_seconds == 0
            || !self.retention.preserve_candidates
            || !self.retention.preserve_evidence
        {
            return Err(DomainError::validation(
                "execution policy limits, names, or retention are incomplete",
            ));
        }
        validate_unique_roots(&self.filesystem.read_roots, "read_roots")?;
        validate_unique_roots(&self.filesystem.write_roots, "write_roots")?;
        let mut denied_names = BTreeSet::new();
        for name in &self.filesystem.denied_names {
            if name.is_empty()
                || name.len() > 255
                || name == "."
                || name == ".."
                || name.contains(['/', '\\', '\0'])
                || name.chars().any(char::is_control)
                || !denied_names.insert(name)
            {
                return Err(DomainError::validation(
                    "filesystem denied_names must be unique safe filename components",
                ));
            }
        }
        if self.network.provider_origins != [REVIEWED_PROVIDER_ORIGIN.to_owned()]
            || self.network.allow_tools
            || self.network.allow_evaluators
        {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "network policy must deny tools/evaluators and permit only the fixed provider origin",
            ));
        }
        let mut approval_tools = BTreeSet::new();
        for tool in &self.approvals.required_for {
            if !matches!(tool.as_str(), "write" | "patch" | "command")
                || !approval_tools.insert(tool)
            {
                return Err(DomainError::validation(
                    "approval requirements contain an unknown or repeated tool",
                ));
            }
        }
        let mut command_ids = BTreeSet::new();
        for command in &self.commands {
            validate_identifier(&command.id, "CommandPolicy.id")?;
            if !command_ids.insert(&command.id)
                || !command.executable.starts_with('/')
                || command.executable.len() > 4096
                || command.executable.contains(['\n', '\0'])
                || !command.argument_schema.is_object()
                || command.timeout_seconds == 0
                || command.timeout_seconds > self.limits.max_command_seconds
                || command.max_output_bytes == 0
                || command.fixed_arguments.len() > 128
            {
                return Err(DomainError::validation(
                    "command policy identity, schema, arguments, or bounds are invalid",
                ));
            }
            require_lowercase_hex(
                &command.executable_sha256,
                64,
                "CommandPolicy.executable_sha256",
            )?;
            if command
                .fixed_arguments
                .iter()
                .any(|argument| argument.len() > 1024 || argument.contains('\0'))
            {
                return Err(DomainError::validation(
                    "fixed command arguments exceed their bounds or contain NUL",
                ));
            }
            if command.environment.len() > 64 {
                return Err(DomainError::validation(
                    "command environment exceeds its entry limit",
                ));
            }
            for (name, value) in &command.environment {
                if !valid_environment_name(name)
                    || value.len() > 1024
                    || value.contains('\0')
                    || sensitive_or_loader_environment(name)
                {
                    return Err(DomainError::new(
                        ErrorCode::PolicyDenied,
                        "command environment contains a credential or loader-control variable",
                    ));
                }
            }
        }
        verify_canonical_hash(self, &self.content_hash, "content_hash")
    }
}

fn validate_unique_roots(roots: &[String], field: &str) -> DomainResult<()> {
    let mut unique = BTreeSet::new();
    for root in roots {
        validate_policy_root(root)?;
        if !unique.insert(root.trim_end_matches('/')) {
            return Err(DomainError::validation(format!(
                "ExecutionPolicy.filesystem.{field} contains a duplicate root"
            )));
        }
    }
    Ok(())
}

fn validate_policy_root(root: &str) -> DomainResult<()> {
    if root == "." {
        return Ok(());
    }
    let root = root.strip_suffix('/').unwrap_or(root);
    if root.is_empty()
        || root.len() > 512
        || root.starts_with('/')
        || root.contains(['\\', '\0'])
        || root.split('/').any(|component| {
            component.is_empty()
                || matches!(component, "." | "..")
                || component.eq_ignore_ascii_case(".git")
                || component.chars().any(char::is_control)
        })
    {
        return Err(DomainError::validation(
            "execution policy roots must be bounded, relative, normalized, and outside Git metadata",
        ));
    }
    Ok(())
}

fn validate_identifier(value: &str, field: &str) -> DomainResult<()> {
    let mut bytes = value.bytes();
    if value.len() > 128
        || !bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        || !bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(DomainError::validation(format!(
            "{field} must match [a-z0-9][a-z0-9-]* and be bounded"
        )));
    }
    Ok(())
}

fn valid_environment_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn sensitive_or_loader_environment(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.starts_with("LD_")
        || upper.starts_with("DYLD_")
        || [
            "KEY",
            "TOKEN",
            "SECRET",
            "PASSWORD",
            "CREDENTIAL",
            "AUTHORIZATION",
            "COOKIE",
        ]
        .iter()
        .any(|fragment| upper.contains(fragment))
}
