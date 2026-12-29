use serde_json::json;
use sintera_domain::{ErrorCode, Event, NewEvent, OffsetDateTime};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const PREVIOUS: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn new_event() -> NewEvent {
    NewEvent::new(
        "event-1",
        "run-1",
        "run.admitted",
        OffsetDateTime::from_unix_timestamp(0).unwrap(),
        "operator",
        BASE,
    )
    .with_request_id("request-1")
}

#[test]
fn event_sealing_is_deterministic_and_produces_a_sha256_hash() {
    let first = Event::seal(new_event(), 1, None).unwrap();
    let second = Event::seal(new_event(), 1, None).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.event_hash.len(), 64);
    assert!(
        first
            .event_hash
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    );
    assert!(first.verify(1, None).is_ok());

    let document = serde_json::to_value(&first).unwrap();
    assert_eq!(document["schema_version"], "1.0");
    assert_eq!(document["type"], "run.admitted");
    assert_eq!(document["sequence"], 1);
    assert_eq!(document["previous_hash"], serde_json::Value::Null);
}

#[test]
fn event_verification_rejects_sequence_previous_hash_and_content_changes() {
    let mut event = Event::seal(new_event(), 2, Some(PREVIOUS.to_owned())).unwrap();
    assert!(event.verify(2, Some(PREVIOUS)).is_ok());
    assert_eq!(
        event.verify(1, Some(PREVIOUS)).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );
    assert_eq!(
        event.verify(2, None).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );

    event.data = json!({"changed": true});
    assert_eq!(
        event.verify(2, Some(PREVIOUS)).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );
}

#[test]
fn event_sealing_rejects_invalid_identity_and_revisions() {
    let mut event = new_event();
    event.base_revision = "invalid".to_owned();
    assert_eq!(
        Event::seal(event, 1, None).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );

    let mut event = new_event();
    event.event_type = "INVALID".to_owned();
    assert_eq!(
        Event::seal(event, 1, None).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );
    assert_eq!(
        Event::seal(new_event(), 0, None).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );
}

#[test]
fn event_deserialization_rejects_unknown_fields() {
    let event = Event::seal(new_event(), 1, None).unwrap();
    let mut document = serde_json::to_value(event).unwrap();
    document["unexpected"] = json!(true);
    assert!(serde_json::from_value::<Event>(document).is_err());
}
