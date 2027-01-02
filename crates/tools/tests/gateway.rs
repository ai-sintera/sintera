mod common;

use serde_json::{Value, json};
use sintera_domain::ErrorCode;
use sintera_tools::{SideEffect, ToolCall, ToolResultStatus};

use common::{Fixture, call, policy};

#[test]
fn registry_exposes_only_bounded_versioned_native_contracts() {
    let fixture = Fixture::new();
    let (gateway, _) = fixture.gateway(policy());
    let schemas = gateway.registry().schemas();
    assert_eq!(schemas.len(), 8);
    assert_eq!(
        schemas
            .iter()
            .map(|schema| schema.name.as_str())
            .collect::<Vec<_>>(),
        [
            "command",
            "git_diff",
            "git_inspect",
            "list",
            "patch",
            "read",
            "search",
            "write"
        ]
    );
    for schema in schemas {
        schema.validate().unwrap();
        assert_eq!(schema.schema_version, "1.0");
        assert_eq!(schema.contract_version, "1.0");
        assert!(schema.timeout_seconds > 0);
        assert!(schema.max_output_bytes > 0);
        assert!(schema.input_schema.to_string().len() <= 16 * 1024);
        match schema.name.as_str() {
            "write" | "patch" | "command" => {
                assert_ne!(schema.side_effect, SideEffect::ReadOnlyIdempotent)
            }
            _ => assert_eq!(schema.side_effect, SideEffect::ReadOnlyIdempotent),
        }
    }
}

#[test]
fn call_and_result_hashes_unknown_versions_and_fields_fail_closed() {
    let fixture = Fixture::new();
    let (gateway, _) = fixture.gateway(policy());
    let call = call("read", json!({"path": "README.md"}));
    call.validate().unwrap();
    let json = serde_json::to_string(&call).unwrap();
    assert_eq!(ToolCall::from_json(&json).unwrap(), call);

    let mut unknown_version = serde_json::to_value(&call).unwrap();
    unknown_version["schema_version"] = Value::String("2.0".into());
    assert_eq!(
        ToolCall::from_json(&unknown_version.to_string())
            .unwrap_err()
            .code(),
        ErrorCode::SchemaVersionUnsupported
    );
    let mut unknown_field = serde_json::to_value(&call).unwrap();
    unknown_field["shell"] = Value::Bool(true);
    assert!(serde_json::from_value::<ToolCall>(unknown_field).is_err());

    let mut unknown_tool = call.clone();
    unknown_tool.tool_name = "shell".into();
    unknown_tool.request_hash.clear();
    assert!(unknown_tool.seal().is_err());
    let mut wrong_version = call.clone();
    wrong_version.tool_contract_version = "2.0".into();
    wrong_version.request_hash.clear();
    assert_eq!(
        wrong_version.seal().unwrap_err().code(),
        ErrorCode::SchemaVersionUnsupported
    );

    let result = gateway.dispatch(call, None).unwrap();
    result.validate().unwrap();
    assert_eq!(result.status, ToolResultStatus::Succeeded);
    assert_eq!(result.data["content"], "base readme\n");
}

#[test]
fn every_allowed_and_denied_call_has_ordered_hash_chained_audit() {
    let fixture = Fixture::new();
    let (gateway, audit) = fixture.gateway(policy());
    let allowed = gateway
        .dispatch(call("read", json!({"path": "README.md"})), None)
        .unwrap();
    assert_eq!(allowed.policy_decision.reason_code, "allowed");
    let denied = gateway
        .dispatch(
            call("write", json!({"path": "../escape", "content": "no"})),
            None,
        )
        .unwrap();
    assert_eq!(denied.status, ToolResultStatus::Denied);
    assert_eq!(denied.policy_decision.effect.as_str(), "deny");
    assert_eq!(denied.policy_decision.reason_code, "path_escape");
    denied.validate().unwrap();

    let events = audit.events();
    let types = events
        .iter()
        .map(|event| event.event_type.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        types,
        [
            "tool.call.evaluated",
            "tool.call.intent_recorded",
            "tool.call.completed",
            "tool.call.evaluated",
            "tool.call.completed"
        ]
    );
    for (index, event) in events.iter().enumerate() {
        let previous = index
            .checked_sub(1)
            .map(|prior| events[prior].event_hash.as_str());
        event.verify((index + 1) as u64, previous).unwrap();
    }
    assert!(events[2].data["result_hash"] == allowed.content_hash);
    assert!(events[4].data["result_hash"] == denied.content_hash);
    assert!(
        !serde_json::to_string(&events)
            .unwrap()
            .contains("base readme")
    );
}

#[test]
fn invalid_arguments_are_denied_before_mutation_and_idempotent_replay_does_not_rewrite() {
    let fixture = Fixture::new();
    let (gateway, audit) = fixture.gateway(policy());
    for arguments in [
        json!({"path": "README.md", "unexpected": true}),
        json!({"path": 7}),
        json!({}),
    ] {
        let result = gateway.dispatch(call("read", arguments), None).unwrap();
        assert_eq!(result.status, ToolResultStatus::Denied);
        assert_eq!(result.policy_decision.reason_code, "invalid_arguments");
    }

    let write = call(
        "write",
        json!({"path": "src/idempotent.txt", "content": "once\n"}),
    );
    let first = gateway.dispatch(write.clone(), None).unwrap();
    let key = write.idempotency_key.clone();
    let replay = gateway.dispatch(write, None).unwrap();
    assert_eq!(first.content_hash, replay.content_hash);
    let mut conflict = call(
        "write",
        json!({"path": "src/idempotent.txt", "content": "twice\n"}),
    );
    conflict.idempotency_key = key;
    conflict.request_hash.clear();
    let conflict = conflict.seal().unwrap();
    let conflict = gateway.dispatch(conflict, None).unwrap();
    assert_eq!(conflict.status, ToolResultStatus::Denied);
    assert_eq!(conflict.policy_decision.reason_code, "idempotency_conflict");
    assert_eq!(
        fs::read_to_string(fixture.worktree.path().join("src/idempotent.txt")).unwrap(),
        "once\n"
    );
    assert_eq!(
        audit
            .events()
            .iter()
            .filter(|event| event.event_type == "tool.call.intent_recorded")
            .count(),
        1
    );
}

#[test]
fn tampered_policy_hash_fails_before_any_tool_call() {
    let fixture = Fixture::new();
    let mut tampered = policy();
    tampered.filesystem.write_roots.clear();
    let error = sintera_tools::ToolGateway::new(
        fixture.worktree.clone(),
        tampered,
        std::sync::Arc::new(sintera_tools::MemoryAudit::new()),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);
    assert!(!fixture.worktree.path().join("src/idempotent.txt").exists());
}

use std::fs;
