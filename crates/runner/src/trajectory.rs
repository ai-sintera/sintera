use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sintera_domain::{DomainError, DomainResult, ErrorCode, OffsetDateTime};
use sintera_model_gateway::{InputRole, ModelRole};

use crate::redaction::{Redactor, merge_redactions};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrajectoryRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrajectoryMessage {
    pub role: TrajectoryRole,
    pub content: String,
    #[serde(with = "time::serde::rfc3339")]
    pub timestamp: OffsetDateTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrajectoryArtifact {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Redaction {
    pub rule: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalTrajectory {
    pub schema_version: String,
    pub id: String,
    pub run_id: String,
    pub task_id: String,
    pub session_id: String,
    pub attempt: u64,
    pub provider: String,
    pub model: String,
    pub harness: String,
    pub candidate_revision: String,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub ended_at: OffsetDateTime,
    pub messages: Vec<TrajectoryMessage>,
    pub artifacts: Vec<TrajectoryArtifact>,
    pub redactions: Vec<Redaction>,
    pub content_hash: String,
}

impl CanonicalTrajectory {
    pub fn normalize(mut self, redactor: &Redactor) -> DomainResult<Self> {
        if self.schema_version != "1.0" {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "canonical trajectory requires exact schema version 1.0",
            ));
        }
        for (field, value) in [
            ("id", &self.id),
            ("run_id", &self.run_id),
            ("task_id", &self.task_id),
            ("session_id", &self.session_id),
            ("provider", &self.provider),
            ("model", &self.model),
        ] {
            if value.trim().is_empty() {
                return Err(DomainError::validation(format!(
                    "trajectory {field} must be nonempty"
                )));
            }
        }
        if self.attempt == 0 || !matches!(self.harness.as_str(), "structured" | "freehand") {
            return Err(DomainError::validation(
                "trajectory attempt or harness violates trajectory.v1",
            ));
        }
        validate_hex(&self.candidate_revision, 40, "candidate_revision")?;
        if self.ended_at < self.started_at || !self.content_hash.is_empty() {
            return Err(DomainError::validation(
                "trajectory timestamps are reversed or content_hash was pre-populated",
            ));
        }
        for artifact in &self.artifacts {
            if artifact.path.trim().is_empty() {
                return Err(DomainError::validation("trajectory artifact path is empty"));
            }
            validate_hex(&artifact.sha256, 64, "artifact sha256")?;
        }
        for redaction in &self.redactions {
            if redaction.rule.trim().is_empty() || redaction.count == 0 {
                return Err(DomainError::validation(
                    "trajectory redaction metadata is invalid",
                ));
            }
        }

        for message in &mut self.messages {
            let (content, records) = redactor.redact(&message.content);
            message.content = content;
            merge_redactions(&mut self.redactions, records);
            if let Some(identifier) = message.tool_call_id.as_mut() {
                let (redacted, records) = redactor.redact(identifier);
                *identifier = redacted;
                merge_redactions(&mut self.redactions, records);
            }
        }
        self.content_hash = self.computed_content_hash()?;
        Ok(self)
    }

    pub fn verify_content_hash(&self) -> bool {
        !self.content_hash.is_empty()
            && self
                .computed_content_hash()
                .is_ok_and(|expected| expected == self.content_hash)
    }

    fn computed_content_hash(&self) -> DomainResult<String> {
        let mut value = serde_json::to_value(self).map_err(|_| {
            DomainError::validation("trajectory could not be converted to canonical JSON")
        })?;
        value
            .as_object_mut()
            .and_then(|object| object.remove("content_hash"))
            .ok_or_else(|| DomainError::validation("trajectory content_hash field is missing"))?;
        let bytes = serde_json::to_vec(&value).map_err(|_| {
            DomainError::validation("trajectory could not be canonically serialized")
        })?;
        Ok(encode_hex(&Sha256::digest(bytes)))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrajectoryMessageV2 {
    pub role: InputRole,
    pub content: String,
    #[serde(with = "time::serde::rfc3339")]
    pub timestamp: OffsetDateTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrajectoryRoundV2 {
    pub round: u64,
    pub model_request_id: String,
    pub model_result_hash: String,
    pub messages: Vec<TrajectoryMessageV2>,
    pub tool_call_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalTrajectoryV2 {
    pub schema_version: String,
    pub id: String,
    pub run_id: String,
    pub task_id: String,
    pub session_id: String,
    pub generation: u64,
    pub attempt: u64,
    pub provider: String,
    pub model: String,
    pub role: ModelRole,
    pub harness: String,
    pub base_revision: String,
    pub candidate_revision: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub ended_at: OffsetDateTime,
    pub rounds: Vec<TrajectoryRoundV2>,
    pub artifacts: Vec<TrajectoryArtifact>,
    pub redactions: Vec<Redaction>,
    pub content_hash: String,
}

impl CanonicalTrajectoryV2 {
    pub fn normalize(mut self, redactor: &Redactor) -> DomainResult<Self> {
        if self.schema_version != "2.0" {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "iterative trajectory requires exact schema version 2.0",
            ));
        }
        for (field, value) in [
            ("id", &self.id),
            ("run_id", &self.run_id),
            ("task_id", &self.task_id),
            ("session_id", &self.session_id),
            ("provider", &self.provider),
            ("model", &self.model),
        ] {
            if value.trim().is_empty() {
                return Err(DomainError::validation(format!(
                    "trajectory v2 {field} must be nonempty"
                )));
            }
        }
        if self.generation == 0
            || self.attempt == 0
            || self.harness != "structured"
            || self.rounds.is_empty()
        {
            return Err(DomainError::validation(
                "trajectory v2 generation, attempt, harness, or rounds are invalid",
            ));
        }
        validate_hex(&self.base_revision, 40, "base_revision")?;
        if let Some(candidate) = &self.candidate_revision {
            validate_hex(candidate, 40, "candidate_revision")?;
        }
        if self.ended_at < self.started_at || !self.content_hash.is_empty() {
            return Err(DomainError::validation(
                "trajectory v2 timestamps are reversed or content_hash was pre-populated",
            ));
        }
        let mut call_ids = std::collections::BTreeSet::new();
        for (index, round) in self.rounds.iter_mut().enumerate() {
            let expected = u64::try_from(index + 1).unwrap_or(u64::MAX);
            if round.round != expected
                || round.model_request_id.trim().is_empty()
                || round.messages.iter().any(|message| {
                    message.content.chars().count() > 262_144
                        || message
                            .tool_call_id
                            .as_deref()
                            .is_some_and(|identifier| identifier.trim().is_empty())
                })
            {
                return Err(DomainError::validation(
                    "trajectory v2 rounds are not contiguous or contain invalid messages",
                ));
            }
            validate_hex(&round.model_result_hash, 64, "model_result_hash")?;
            for call_id in &mut round.tool_call_ids {
                if !call_ids.insert(call_id.clone()) {
                    return Err(DomainError::validation(
                        "trajectory v2 tool call identities must be unique within a role",
                    ));
                }
                let (redacted, records) = redactor.redact(call_id);
                *call_id = redacted;
                merge_redactions(&mut self.redactions, records);
            }
            for message in &mut round.messages {
                let (content, records) = redactor.redact(&message.content);
                message.content = content;
                merge_redactions(&mut self.redactions, records);
                if let Some(identifier) = message.tool_call_id.as_mut() {
                    let (redacted, records) = redactor.redact(identifier);
                    *identifier = redacted;
                    merge_redactions(&mut self.redactions, records);
                }
            }
        }
        for artifact in &self.artifacts {
            if artifact.path.trim().is_empty() {
                return Err(DomainError::validation(
                    "trajectory v2 artifact path is empty",
                ));
            }
            validate_hex(&artifact.sha256, 64, "artifact sha256")?;
        }
        for redaction in &self.redactions {
            if redaction.rule.trim().is_empty() || redaction.count == 0 {
                return Err(DomainError::validation(
                    "trajectory v2 redaction metadata is invalid",
                ));
            }
        }
        self.content_hash = self.computed_content_hash()?;
        Ok(self)
    }

    pub fn verify_content_hash(&self) -> bool {
        !self.content_hash.is_empty()
            && self
                .computed_content_hash()
                .is_ok_and(|expected| expected == self.content_hash)
    }

    fn computed_content_hash(&self) -> DomainResult<String> {
        let mut value = serde_json::to_value(self).map_err(|_| {
            DomainError::validation("trajectory v2 could not be converted to canonical JSON")
        })?;
        value
            .as_object_mut()
            .and_then(|object| object.remove("content_hash"))
            .ok_or_else(|| {
                DomainError::validation("trajectory v2 content_hash field is missing")
            })?;
        let bytes = serde_json::to_vec(&value).map_err(|_| {
            DomainError::validation("trajectory v2 could not be canonically serialized")
        })?;
        Ok(encode_hex(&Sha256::digest(bytes)))
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

fn validate_hex(value: &str, length: usize, field: &str) -> DomainResult<()> {
    if value.len() != length
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(DomainError::validation(format!(
            "trajectory {field} must contain {length} lowercase hexadecimal characters"
        )));
    }
    Ok(())
}
