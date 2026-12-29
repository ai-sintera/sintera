use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use crate::{
    DomainError, DomainResult,
    error::{require_lowercase_hex, require_nonempty, validate_revision},
    model::SCHEMA_VERSION,
};

#[derive(Debug, Clone, PartialEq)]
pub struct NewEvent {
    pub event_id: String,
    pub run_id: String,
    pub event_type: String,
    pub occurred_at: OffsetDateTime,
    pub actor: String,
    pub request_id: Option<String>,
    pub data: Value,
    pub base_revision: String,
    pub candidate_revision: Option<String>,
}

impl NewEvent {
    pub fn new(
        event_id: impl Into<String>,
        run_id: impl Into<String>,
        event_type: impl Into<String>,
        occurred_at: OffsetDateTime,
        actor: impl Into<String>,
        base_revision: impl Into<String>,
    ) -> Self {
        Self {
            event_id: event_id.into(),
            run_id: run_id.into(),
            event_type: event_type.into(),
            occurred_at,
            actor: actor.into(),
            request_id: None,
            data: Value::Object(serde_json::Map::new()),
            base_revision: base_revision.into(),
            candidate_revision: None,
        }
    }

    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }

    pub fn with_candidate_revision(mut self, candidate_revision: impl Into<String>) -> Self {
        self.candidate_revision = Some(candidate_revision.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub schema_version: String,
    pub event_id: String,
    pub run_id: String,
    pub sequence: u64,
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    pub actor: String,
    pub request_id: Option<String>,
    pub data: Value,
    pub base_revision: String,
    pub candidate_revision: Option<String>,
    pub previous_hash: Option<String>,
    pub event_hash: String,
}

#[derive(Serialize)]
struct EventHashInput<'a> {
    schema_version: &'a str,
    event_id: &'a str,
    run_id: &'a str,
    sequence: u64,
    #[serde(rename = "type")]
    event_type: &'a str,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: &'a OffsetDateTime,
    actor: &'a str,
    request_id: &'a Option<String>,
    data: &'a Value,
    base_revision: &'a str,
    candidate_revision: &'a Option<String>,
    previous_hash: &'a Option<String>,
}

impl Event {
    pub fn seal(
        event: NewEvent,
        sequence: u64,
        previous_hash: Option<String>,
    ) -> DomainResult<Self> {
        if sequence == 0 {
            return Err(DomainError::validation(
                "Event.sequence must be at least one",
            ));
        }
        require_nonempty(&event.event_id, "Event.event_id")?;
        require_nonempty(&event.run_id, "Event.run_id")?;
        require_nonempty(&event.actor, "Event.actor")?;
        validate_event_type(&event.event_type)?;
        if let Some(request_id) = &event.request_id {
            require_nonempty(request_id, "Event.request_id")?;
        }
        if !event.data.is_object() {
            return Err(DomainError::validation("Event.data must be an object"));
        }
        validate_revision(&event.base_revision, "Event.base_revision")?;
        if let Some(candidate) = &event.candidate_revision {
            validate_revision(candidate, "Event.candidate_revision")?;
        }
        if let Some(previous) = &previous_hash {
            require_lowercase_hex(previous, 64, "Event.previous_hash")?;
        }

        let input = EventHashInput {
            schema_version: SCHEMA_VERSION,
            event_id: &event.event_id,
            run_id: &event.run_id,
            sequence,
            event_type: &event.event_type,
            occurred_at: &event.occurred_at,
            actor: &event.actor,
            request_id: &event.request_id,
            data: &event.data,
            base_revision: &event.base_revision,
            candidate_revision: &event.candidate_revision,
            previous_hash: &previous_hash,
        };
        let event_hash = calculate_hash(&input)?;
        Ok(Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            event_id: event.event_id,
            run_id: event.run_id,
            sequence,
            event_type: event.event_type,
            occurred_at: event.occurred_at,
            actor: event.actor,
            request_id: event.request_id,
            data: event.data,
            base_revision: event.base_revision,
            candidate_revision: event.candidate_revision,
            previous_hash,
            event_hash,
        })
    }

    pub fn verify(
        &self,
        expected_sequence: u64,
        expected_previous_hash: Option<&str>,
    ) -> DomainResult<()> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(DomainError::new(
                crate::ErrorCode::SchemaVersionUnsupported,
                format!(
                    "Event.schema_version {} is not supported",
                    self.schema_version
                ),
            ));
        }
        if self.sequence != expected_sequence {
            return Err(DomainError::validation(format!(
                "Event.sequence {} does not match expected {expected_sequence}",
                self.sequence
            )));
        }
        if self.previous_hash.as_deref() != expected_previous_hash {
            return Err(DomainError::validation(
                "Event.previous_hash does not match the preceding event",
            ));
        }
        let input = EventHashInput {
            schema_version: &self.schema_version,
            event_id: &self.event_id,
            run_id: &self.run_id,
            sequence: self.sequence,
            event_type: &self.event_type,
            occurred_at: &self.occurred_at,
            actor: &self.actor,
            request_id: &self.request_id,
            data: &self.data,
            base_revision: &self.base_revision,
            candidate_revision: &self.candidate_revision,
            previous_hash: &self.previous_hash,
        };
        if calculate_hash(&input)? != self.event_hash {
            return Err(DomainError::validation(
                "Event.event_hash does not match the canonical event content",
            ));
        }
        Ok(())
    }
}

fn calculate_hash(input: &EventHashInput<'_>) -> DomainResult<String> {
    let canonical = serde_json::to_vec(input)
        .map_err(|error| DomainError::validation(format!("cannot canonicalize Event: {error}")))?;
    let digest = Sha256::digest(canonical);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(64);
    for byte in digest {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    Ok(encoded)
}

fn validate_event_type(value: &str) -> DomainResult<()> {
    let mut segments = value.split('.');
    let first = segments.next().unwrap_or_default();
    let first_valid = !first.is_empty()
        && first
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
        && first
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    let mut segment_count = 1;
    let remaining_valid = segments.all(|segment| {
        segment_count += 1;
        !segment.is_empty()
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    });
    if !first_valid || !remaining_valid || segment_count < 2 {
        return Err(DomainError::validation(
            "Event.type does not match the versioned event-name pattern",
        ));
    }
    Ok(())
}
