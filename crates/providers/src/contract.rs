use serde::{Deserialize, Serialize};
use serde_json::Value;
use sintera_domain::{DomainError, DomainResult, ErrorCode, TaskRole};

pub const PROVIDER_SCHEMA_VERSION: &str = "1.0";
pub const MAX_BRIEF_CHARS: usize = 32_768;
pub const MAX_CONTEXT_CHARS: usize = 65_536;
pub const MAX_MESSAGES: usize = 64;
pub const MAX_MESSAGE_CHARS: usize = 65_536;
pub const MAX_WRITES: usize = 32;
pub const MAX_WRITE_PATH_CHARS: usize = 512;
pub const MAX_WRITE_CHARS: usize = 262_144;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderRequest {
    pub schema_version: String,
    pub run_id: String,
    pub task_id: String,
    pub session_id: String,
    pub attempt: u64,
    pub role: TaskRole,
    pub harness: String,
    pub brief: String,
    pub base_revision: String,
    pub candidate_revision: Option<String>,
    pub context: String,
}

impl ProviderRequest {
    pub fn validate(&self) -> DomainResult<()> {
        validate_version(&self.schema_version)?;
        for (name, value) in [
            ("run_id", &self.run_id),
            ("task_id", &self.task_id),
            ("session_id", &self.session_id),
            ("brief", &self.brief),
        ] {
            if value.trim().is_empty() {
                return Err(DomainError::validation(format!(
                    "provider {name} must be nonempty"
                )));
            }
        }
        if self.attempt == 0 {
            return Err(DomainError::validation(
                "provider attempt must be at least one",
            ));
        }
        if self.role == TaskRole::Evaluator || self.harness != "structured" {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "T020 accepts only structured planner, worker, and reviewer requests",
            ));
        }
        validate_revision(&self.base_revision, "base_revision")?;
        if let Some(candidate) = &self.candidate_revision {
            validate_revision(candidate, "candidate_revision")?;
        }
        if self.brief.chars().count() > MAX_BRIEF_CHARS
            || self.context.chars().count() > MAX_CONTEXT_CHARS
        {
            return Err(DomainError::validation(
                "provider request text exceeds its limit",
            ));
        }
        Ok(())
    }

    pub fn to_json(&self) -> DomainResult<String> {
        self.validate()?;
        serde_json::to_string(self).map_err(|_| {
            DomainError::validation("provider request could not be serialized as JSON")
        })
    }

    pub fn from_json(input: &str) -> DomainResult<Self> {
        let value: Value = serde_json::from_str(input)
            .map_err(|_| DomainError::validation("provider request is not valid JSON"))?;
        require_fields(
            &value,
            &[
                "schema_version",
                "run_id",
                "task_id",
                "session_id",
                "attempt",
                "role",
                "harness",
                "brief",
                "base_revision",
                "candidate_revision",
                "context",
            ],
        )?;
        let request: Self = serde_json::from_value(value).map_err(|_| {
            DomainError::validation("provider request does not match provider-request.v1")
        })?;
        request.validate()?;
        Ok(request)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderMessageRole {
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderMessage {
    pub role: ProviderMessageRole,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderWrite {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecision {
    Approved,
    ChangesRequested,
}

impl ReviewDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::ChangesRequested => "changes_requested",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderReview {
    pub decision: ReviewDecision,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderResponse {
    pub schema_version: String,
    pub messages: Vec<ProviderMessage>,
    pub writes: Vec<ProviderWrite>,
    pub review: Option<ProviderReview>,
}

impl ProviderResponse {
    pub fn validate(&self) -> DomainResult<()> {
        validate_version(&self.schema_version)?;
        if self.messages.len() > MAX_MESSAGES || self.writes.len() > MAX_WRITES {
            return Err(DomainError::validation(
                "provider response exceeds item limits",
            ));
        }
        for message in &self.messages {
            if message.content.chars().count() > MAX_MESSAGE_CHARS
                || message
                    .tool_call_id
                    .as_deref()
                    .is_some_and(|identifier| identifier.trim().is_empty())
            {
                return Err(DomainError::validation(
                    "provider message exceeds contract limits",
                ));
            }
        }
        for write in &self.writes {
            if write.path.trim().is_empty()
                || write.path.chars().count() > MAX_WRITE_PATH_CHARS
                || write.content.chars().count() > MAX_WRITE_CHARS
            {
                return Err(DomainError::validation(
                    "provider write exceeds contract limits",
                ));
            }
        }
        if let Some(review) = &self.review
            && (review.summary.trim().is_empty()
                || review.summary.chars().count() > MAX_MESSAGE_CHARS)
        {
            return Err(DomainError::validation(
                "provider review summary is invalid",
            ));
        }
        Ok(())
    }

    pub fn from_json(input: &str) -> DomainResult<Self> {
        let value: Value = serde_json::from_str(input)
            .map_err(|_| DomainError::validation("provider response is not valid JSON"))?;
        if value.get("schema_version").and_then(Value::as_str) != Some(PROVIDER_SCHEMA_VERSION) {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "provider response must use exact schema version 1.0",
            ));
        }
        require_fields(&value, &["schema_version", "messages", "writes", "review"])?;
        if value
            .get("messages")
            .and_then(Value::as_array)
            .is_some_and(|messages| {
                messages.iter().any(|message| {
                    message
                        .get("tool_call_id")
                        .is_some_and(|identifier| identifier.is_null())
                })
            })
        {
            return Err(DomainError::validation(
                "provider tool_call_id must be omitted or contain a nonempty string",
            ));
        }
        let response: Self = serde_json::from_value(value).map_err(|_| {
            DomainError::validation("provider response does not match provider-response.v1")
        })?;
        response.validate()?;
        Ok(response)
    }
}

fn require_fields(value: &Value, fields: &[&str]) -> DomainResult<()> {
    let object = value
        .as_object()
        .ok_or_else(|| DomainError::validation("provider payload must be a JSON object"))?;
    if fields.iter().any(|field| !object.contains_key(*field)) {
        return Err(DomainError::validation(
            "provider payload is missing a required field, including required nullable fields",
        ));
    }
    Ok(())
}

fn validate_version(version: &str) -> DomainResult<()> {
    if version != PROVIDER_SCHEMA_VERSION {
        return Err(DomainError::new(
            ErrorCode::SchemaVersionUnsupported,
            "provider payload must use exact schema version 1.0",
        ));
    }
    Ok(())
}

fn validate_revision(value: &str, field: &str) -> DomainResult<()> {
    if value.len() != 40
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(DomainError::validation(format!(
            "provider {field} must contain 40 lowercase hexadecimal characters"
        )));
    }
    Ok(())
}
