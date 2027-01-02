use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sintera_domain::OffsetDateTime;
use sintera_model_gateway::{
    ApprovalPolicy, Budget, CommandPolicy, DisclosureGrant, ErrorCode, ExecutionPolicy,
    FilesystemPolicy, InputRole, InputSource, InputSourceKind, ModelAttemptOutcome, ModelEvent,
    ModelEventType, ModelGateway, ModelInput, ModelProvider, ModelRequest, ModelResult, ModelRole,
    NetworkDefault, NetworkPolicy, PriceProfile, ProviderError, ProviderProfile, ResourceLimits,
    RetentionPolicy, RetryPolicy, RunConfiguration, StopReason, StructuredOutput, ToolDefinition,
    TransmissionPhase, UsageStatus,
};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const MODEL: &str = "operator-pinned-exact-model-id";

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn profile() -> ProviderProfile {
    ProviderProfile {
        schema_version: "1.0".into(),
        id: "openai-reviewed-coding-profile".into(),
        provider: "openai".into(),
        protocol: "openai_responses_v1".into(),
        endpoint: "https://api.openai.com/v1/responses".into(),
        model: MODEL.into(),
        capabilities: sintera_model_gateway::ModelCapabilities {
            streaming: true,
            structured_output: true,
            native_tool_calling: true,
        },
        max_context_tokens: 200_000,
        max_output_tokens: 16_384,
        price: Some(PriceProfile {
            id: "reviewed-price".into(),
            currency: "USD".into(),
            input_micro_usd_per_million: 1_000_000,
            output_micro_usd_per_million: 2_000_000,
            source_hash: "01".repeat(32),
        }),
        content_hash: String::new(),
    }
    .seal()
    .unwrap()
}

fn configuration() -> RunConfiguration {
    RunConfiguration {
        schema_version: "1.0".into(),
        id: "config-run-001".into(),
        run_id: "run-001".into(),
        mode: "real".into(),
        provider_profile_id: profile().id,
        provider_profile_hash: profile().content_hash,
        credential_reference: "env:OPENAI_API_KEY".into(),
        evaluator_packs: vec![sintera_model_gateway::EvaluatorPackReference {
            id: "rust-real-checks".into(),
            version: "2.0.0".into(),
            content_hash: "ab".repeat(32),
        }],
        execution_policy_hash: String::new(),
        disclosure_grant_hash: String::new(),
        budgets: Budget {
            max_provider_calls: 4,
            max_input_tokens: 100_000,
            max_output_tokens: 20_000,
            max_elapsed_seconds: 900,
            max_cost_micro_usd: Some(500_000),
            currency: "USD".into(),
        },
        repair: sintera_model_gateway::RepairBudget {
            max_attempts: 2,
            max_no_progress: 1,
        },
        retention: RetentionPolicy {
            preserve_candidates: true,
            preserve_evidence: true,
            disposable_worktree: true,
        },
        created_at: now(),
        content_hash: String::new(),
    }
}

fn grant() -> DisclosureGrant {
    DisclosureGrant {
        schema_version: "1.0".into(),
        id: "disclosure-run-001".into(),
        operator: "local-operator".into(),
        provider_origin: "https://api.openai.com".into(),
        brief_allowed: true,
        allowed_paths: vec!["src/".into(), "tests/".into(), "README.md".into()],
        allowed_data_categories: vec![
            "source".into(),
            "tests".into(),
            "documentation".into(),
            "tool_output".into(),
        ],
        created_at: OffsetDateTime::parse(
            "2026-01-01T00:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap(),
        expires_at: OffsetDateTime::parse(
            "2100-01-01T00:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap(),
        content_hash: String::new(),
    }
    .seal()
    .unwrap()
}

fn policy() -> ExecutionPolicy {
    ExecutionPolicy {
        schema_version: "1.0".into(),
        id: "local-real-execution".into(),
        version: "1.0.0".into(),
        filesystem: FilesystemPolicy {
            read_roots: vec![".".into()],
            write_roots: vec!["src/".into(), "tests/".into()],
            denied_names: vec![".git".into(), ".env".into(), "credentials.json".into()],
        },
        commands: Vec::<CommandPolicy>::new(),
        network: NetworkPolicy {
            default: NetworkDefault::Deny,
            provider_origins: vec!["https://api.openai.com".into()],
            allow_tools: false,
            allow_evaluators: false,
        },
        approvals: ApprovalPolicy {
            required_for: vec![],
            max_lifetime_seconds: 300,
        },
        limits: ResourceLimits {
            max_file_bytes: 1_048_576,
            max_tool_output_bytes: 65_536,
            max_tool_calls: 64,
            max_command_seconds: 120,
        },
        retention: RetentionPolicy {
            preserve_candidates: true,
            preserve_evidence: true,
            disposable_worktree: true,
        },
        content_hash: String::new(),
    }
    .seal()
    .unwrap()
}

fn bound_configuration() -> RunConfiguration {
    let mut configuration = configuration();
    configuration.execution_policy_hash = policy().content_hash;
    configuration.disclosure_grant_hash = grant().content_hash;
    configuration.seal().unwrap()
}

fn request() -> ModelRequest {
    ModelRequest {
        schema_version: "1.0".into(),
        request_id: "model-request-001".into(),
        run_id: "run-001".into(),
        task_id: "task-worker".into(),
        session_id: "session-worker".into(),
        generation: 1,
        attempt: 1,
        round: 1,
        role: ModelRole::Worker,
        provider_profile_hash: profile().content_hash,
        model: MODEL.into(),
        disclosure_grant_hash: grant().content_hash,
        policy_hash: policy().content_hash,
        base_revision: BASE.into(),
        candidate_revision: None,
        input: vec![ModelInput {
            role: InputRole::User,
            content: "Fix the declared test.".into(),
            tool_call_id: None,
            tool_calls: None,
            source: InputSource {
                kind: InputSourceKind::Brief,
                path: None,
            },
        }],
        tools: vec![],
        structured_output: None,
        max_output_tokens: 128,
        timeout_ms: 30_000,
        request_hash: String::new(),
    }
    .seal()
    .unwrap()
}

#[derive(Clone)]
enum Script {
    Events(Vec<ModelEvent>),
    Failure(TransmissionPhase, ErrorCode),
}

struct ScriptedProvider {
    profile: ProviderProfile,
    scripts: Arc<Mutex<VecDeque<Script>>>,
}

impl ScriptedProvider {
    fn new(scripts: Vec<Script>) -> (Self, Arc<Mutex<VecDeque<Script>>>) {
        let scripts = Arc::new(Mutex::new(VecDeque::from(scripts)));
        (
            Self {
                profile: profile(),
                scripts: Arc::clone(&scripts),
            },
            scripts,
        )
    }
}

impl ModelProvider for ScriptedProvider {
    fn profile(&self) -> &ProviderProfile {
        &self.profile
    }

    fn stream(
        &self,
        _request: &ModelRequest,
        sink: &mut dyn FnMut(ModelEvent) -> Result<(), sintera_model_gateway::ModelError>,
    ) -> Result<(), ProviderError> {
        match self.scripts.lock().unwrap().pop_front().unwrap() {
            Script::Events(events) => {
                for event in events {
                    sink(event).map_err(ProviderError::ambiguous)?;
                }
                Ok(())
            }
            Script::Failure(phase, code) => Err(ProviderError::new(
                sintera_model_gateway::ModelError::new(code, "scripted provider failure"),
                phase,
            )),
        }
    }
}

fn event(request: &ModelRequest, sequence: u64, kind: ModelEventType, data: Value) -> ModelEvent {
    ModelEvent {
        schema_version: "1.0".into(),
        request_id: request.request_id.clone(),
        sequence,
        event_type: kind,
        data,
        occurred_at: now(),
    }
}

fn completed_events(request: &ModelRequest) -> Vec<ModelEvent> {
    vec![
        event(
            request,
            1,
            ModelEventType::Created,
            json!({"response_id": "resp_001", "model": MODEL}),
        ),
        event(
            request,
            2,
            ModelEventType::TextDelta,
            json!({"item_id": "msg_001", "delta": "Done"}),
        ),
        event(
            request,
            3,
            ModelEventType::Completed,
            json!({
                "response_id": "resp_001",
                "model": MODEL,
                "usage": {"input_tokens": 100, "output_tokens": 20}
            }),
        ),
    ]
}

fn gateway_with(
    provider: ScriptedProvider,
    configuration: RunConfiguration,
    grant: DisclosureGrant,
    retry: RetryPolicy,
) -> ModelGateway {
    ModelGateway::new(Box::new(provider), configuration, grant, policy(), retry).unwrap()
}

#[test]
fn valid_call_records_provider_model_usage_latency_cost_and_hash() {
    let (provider, _) = ScriptedProvider::new(vec![Script::Events(completed_events(&request()))]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    let result = gateway.call(request()).unwrap();
    assert_eq!(result.provider, "openai");
    assert_eq!(result.model, MODEL);
    assert_eq!(result.provider_response_id.as_deref(), Some("resp_001"));
    assert_eq!(result.stop_reason, StopReason::Completed);
    assert_eq!(result.messages[0].content, "Done");
    assert_eq!(result.usage.status, UsageStatus::Complete);
    assert_eq!(result.usage.input_tokens, Some(100));
    assert_eq!(result.usage.output_tokens, Some(20));
    assert_eq!(result.usage.cost_micro_usd, Some(140));
    assert!(result.latency_ms > 0 || result.finished_at >= result.started_at);
    result.validate().unwrap();
    assert_eq!(gateway.attempts().len(), 1);
    assert_eq!(
        gateway.attempts()[0].outcome,
        ModelAttemptOutcome::Completed
    );
    assert_eq!(gateway.budget().provider_calls, 1);
    assert_eq!(gateway.budget().input_tokens, 100);
    assert_eq!(gateway.budget().output_tokens, 20);
    assert_eq!(gateway.budget().cost_micro_usd, 140);
}

#[test]
fn every_unsupported_required_capability_fails_before_provider_invocation() {
    for capability in ["streaming", "structured_output", "native_tool_calling"] {
        let mut unsupported = profile();
        match capability {
            "streaming" => unsupported.capabilities.streaming = false,
            "structured_output" => unsupported.capabilities.structured_output = false,
            _ => unsupported.capabilities.native_tool_calling = false,
        }
        unsupported = unsupported.seal().unwrap();
        let mut configuration = bound_configuration();
        configuration.provider_profile_hash = unsupported.content_hash.clone();
        configuration = configuration.seal().unwrap();
        let (mut provider, scripts) = ScriptedProvider::new(vec![]);
        provider.profile = unsupported;
        let error = ModelGateway::new(
            Box::new(provider),
            configuration,
            grant(),
            policy(),
            RetryPolicy::none(),
        )
        .expect_err("unsupported capability must fail admission");
        assert_eq!(error.code(), ErrorCode::CapabilityUnsupported);
        assert!(scripts.lock().unwrap().is_empty());
    }
}

#[test]
fn request_identity_hash_and_contract_major_are_checked_before_execution() {
    let (provider, scripts) =
        ScriptedProvider::new(vec![Script::Events(completed_events(&request()))]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    let mut invalid = request();
    invalid.request_hash = "00".repeat(32);
    assert_eq!(
        gateway.call(invalid).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );
    let mut invalid = request();
    invalid.schema_version = "2.0".into();
    assert_eq!(
        gateway.call(invalid).unwrap_err().code(),
        ErrorCode::ContractVersionUnsupported
    );
    let mut invalid = request();
    invalid.model = "another-model".into();
    invalid = invalid.seal().unwrap();
    assert_eq!(
        gateway.call(invalid).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );
    assert_eq!(scripts.lock().unwrap().len(), 1);
}

#[test]
fn disclosure_is_denied_for_unapproved_brief_paths_and_categories() {
    let mut denied_grant = grant();
    denied_grant.brief_allowed = false;
    denied_grant = denied_grant.seal().unwrap();
    let mut configuration = bound_configuration();
    configuration.disclosure_grant_hash = denied_grant.content_hash.clone();
    configuration = configuration.seal().unwrap();
    let (provider, _scripts) = ScriptedProvider::new(vec![]);
    let mut gateway = ModelGateway::new(
        Box::new(provider),
        configuration,
        denied_grant.clone(),
        policy(),
        RetryPolicy::none(),
    )
    .unwrap();
    let mut denied_request = request();
    denied_request.disclosure_grant_hash = denied_grant.content_hash.clone();
    denied_request = denied_request.seal().unwrap();
    assert_eq!(
        gateway.call(denied_request).unwrap_err().code(),
        ErrorCode::DisclosureDenied
    );

    let (provider, scripts) = ScriptedProvider::new(vec![]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    for input in [
        ModelInput {
            role: InputRole::User,
            content: "unapproved source".into(),
            tool_call_id: None,
            tool_calls: None,
            source: InputSource {
                kind: InputSourceKind::Repository,
                path: Some("private/key.pem".into()),
            },
        },
        ModelInput {
            role: InputRole::User,
            content: "unapproved reviewer feedback".into(),
            tool_call_id: None,
            tool_calls: None,
            source: InputSource {
                kind: InputSourceKind::ReviewerFeedback,
                path: None,
            },
        },
    ] {
        let mut denied = request();
        denied.input = vec![input];
        denied = denied.seal().unwrap();
        assert_eq!(
            gateway.call(denied).unwrap_err().code(),
            ErrorCode::DisclosureDenied
        );
    }
    assert!(scripts.lock().unwrap().is_empty());
}

#[test]
fn valid_repository_tool_and_reviewer_inputs_stay_within_the_grant() {
    let (provider, _) = ScriptedProvider::new(vec![Script::Events(completed_events(&request()))]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    let mut authorized = request();
    authorized.input = vec![
        ModelInput {
            role: InputRole::User,
            content: "source".into(),
            tool_call_id: None,
            tool_calls: None,
            source: InputSource {
                kind: InputSourceKind::Repository,
                path: Some("src/lib.rs".into()),
            },
        },
        ModelInput {
            role: InputRole::Assistant,
            content: String::new(),
            tool_call_id: None,
            tool_calls: Some(vec![sintera_model_gateway::CanonicalToolCall {
                call_id: "call_001".into(),
                name: "read".into(),
                arguments: json!({"path": "src/lib.rs"}),
            }]),
            source: InputSource {
                kind: InputSourceKind::ModelOutput,
                path: None,
            },
        },
        ModelInput {
            role: InputRole::Tool,
            content: "tool output".into(),
            tool_call_id: Some("call_001".into()),
            tool_calls: None,
            source: InputSource {
                kind: InputSourceKind::ToolResult,
                path: Some("src/lib.rs".into()),
            },
        },
    ];
    authorized.tools = vec![ToolDefinition {
        name: "read".into(),
        contract_version: "1.0".into(),
        input_schema: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {"path": {"type": "string"}}}),
    }];
    gateway.call(authorized.seal().unwrap()).unwrap();
}

#[test]
fn structured_output_and_native_function_calls_are_validated_before_return() {
    let mut structured_request = request();
    structured_request.structured_output = Some(StructuredOutput {
        name: "review".into(),
        schema: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["summary"],
            "properties": {"summary": {"type": "string"}}
        }),
    });
    structured_request = structured_request.seal().unwrap();
    let events = vec![
        event(
            &structured_request,
            1,
            ModelEventType::Created,
            json!({"response_id": "resp_structured", "model": MODEL}),
        ),
        event(
            &structured_request,
            2,
            ModelEventType::TextDelta,
            json!({"item_id": "msg_001", "delta": "{\"summary\":\"ok\"}"}),
        ),
        event(
            &structured_request,
            3,
            ModelEventType::Completed,
            json!({"response_id": "resp_structured", "model": MODEL, "usage": {"input_tokens": 10, "output_tokens": 5}}),
        ),
    ];
    let (provider, _) = ScriptedProvider::new(vec![Script::Events(events)]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    let result = gateway.call(structured_request).unwrap();
    assert_eq!(result.structured_output.unwrap()["summary"], "ok");

    let mut tool_request = request();
    tool_request.tools = vec![ToolDefinition {
        name: "read".into(),
        contract_version: "1.0".into(),
        input_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["path"],
            "properties": {"path": {"type": "string", "minLength": 1}}
        }),
    }];
    tool_request = tool_request.seal().unwrap();
    let events = vec![
        event(
            &tool_request,
            1,
            ModelEventType::Created,
            json!({"response_id": "resp_tool", "model": MODEL}),
        ),
        event(
            &tool_request,
            2,
            ModelEventType::ToolCallDelta,
            json!({"call_id": "call_001", "name": "read", "delta": "{\"path\":"}),
        ),
        event(
            &tool_request,
            3,
            ModelEventType::ToolCallDelta,
            json!({"call_id": "call_001", "name": "read", "delta": "\"src/lib.rs\"}"}),
        ),
        event(
            &tool_request,
            4,
            ModelEventType::ToolCallDone,
            json!({"call_id": "call_001"}),
        ),
        event(
            &tool_request,
            5,
            ModelEventType::Completed,
            json!({"response_id": "resp_tool", "model": MODEL, "usage": {"input_tokens": 10, "output_tokens": 5}}),
        ),
    ];
    let (provider, _) = ScriptedProvider::new(vec![Script::Events(events)]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    let result = gateway.call(tool_request).unwrap();
    assert_eq!(result.stop_reason, StopReason::ToolUse);
    assert_eq!(result.tool_calls[0].name, "read");
    assert_eq!(result.tool_calls[0].arguments["path"], "src/lib.rs");
}

#[test]
fn malformed_structured_output_and_tool_arguments_never_produce_a_result() {
    for (structured, invalid_text) in [(true, "not-json"), (true, "{\"extra\":1}")] {
        let mut invalid_request = request();
        invalid_request.structured_output = structured.then(|| StructuredOutput {
            name: "result".into(),
            schema: json!({
                "type": "object", "additionalProperties": false,
                "required": ["summary"], "properties": {"summary": {"type": "string"}}
            }),
        });
        invalid_request = invalid_request.seal().unwrap();
        let events = vec![
            event(
                &invalid_request,
                1,
                ModelEventType::Created,
                json!({"response_id": "resp_bad", "model": MODEL}),
            ),
            event(
                &invalid_request,
                2,
                ModelEventType::TextDelta,
                json!({"item_id": "msg_001", "delta": invalid_text}),
            ),
            event(
                &invalid_request,
                3,
                ModelEventType::Completed,
                json!({"response_id": "resp_bad", "model": MODEL, "usage": {"input_tokens": 1, "output_tokens": 1}}),
            ),
        ];
        let (provider, _) = ScriptedProvider::new(vec![Script::Events(events)]);
        let mut gateway = gateway_with(
            provider,
            bound_configuration(),
            grant(),
            RetryPolicy::none(),
        );
        assert_eq!(
            gateway.call(invalid_request).unwrap_err().code(),
            ErrorCode::ContractValidationFailed
        );
    }

    let mut tool_request = request();
    tool_request.tools = vec![ToolDefinition {
        name: "read".into(),
        contract_version: "1.0".into(),
        input_schema: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {"path": {"type": "string"}}}),
    }];
    tool_request = tool_request.seal().unwrap();
    for (name, arguments) in [
        ("write", "{\"path\":\"src/lib.rs\"}"),
        ("read", "not-json"),
        ("read", "{\"path\":1}"),
    ] {
        let events = vec![
            event(
                &tool_request,
                1,
                ModelEventType::Created,
                json!({"response_id": "resp_bad_tool", "model": MODEL}),
            ),
            event(
                &tool_request,
                2,
                ModelEventType::ToolCallDelta,
                json!({"call_id": "call_bad", "name": name, "delta": arguments}),
            ),
            event(
                &tool_request,
                3,
                ModelEventType::ToolCallDone,
                json!({"call_id": "call_bad"}),
            ),
            event(
                &tool_request,
                4,
                ModelEventType::Completed,
                json!({"response_id": "resp_bad_tool", "model": MODEL, "usage": {"input_tokens": 1, "output_tokens": 1}}),
            ),
        ];
        let (provider, _) = ScriptedProvider::new(vec![Script::Events(events)]);
        let mut gateway = gateway_with(
            provider,
            bound_configuration(),
            grant(),
            RetryPolicy::none(),
        );
        assert_eq!(
            gateway.call(tool_request.clone()).unwrap_err().code(),
            ErrorCode::ContractValidationFailed
        );
    }
}

#[test]
fn reordered_duplicate_oversized_and_incomplete_streams_fail_closed() {
    let valid = completed_events(&request());
    let mut cases = vec![valid[..2].to_vec(), {
        let mut duplicate = valid.clone();
        duplicate.push(duplicate.last().unwrap().clone());
        duplicate
    }];
    let mut reordered = valid.clone();
    reordered.swap(1, 2);
    cases.push(reordered);
    let mut wrong_request = valid.clone();
    wrong_request[1].request_id = "another-request".into();
    cases.push(wrong_request);
    let mut unknown_version = valid.clone();
    unknown_version[0].schema_version = "2.0".into();
    cases.push(unknown_version);
    let mut flood = vec![valid[0].clone()];
    flood.push(event(
        &request(),
        2,
        ModelEventType::TextDelta,
        json!({"item_id": "msg_001", "delta": "x".repeat(262_145)}),
    ));
    flood.push(valid[2].clone());
    cases.push(flood);

    for events in cases {
        let (provider, _) = ScriptedProvider::new(vec![Script::Events(events)]);
        let mut gateway = gateway_with(
            provider,
            bound_configuration(),
            grant(),
            RetryPolicy::none(),
        );
        let error = gateway.call(request()).unwrap_err();
        assert!(
            matches!(
                error.code(),
                ErrorCode::ContractValidationFailed
                    | ErrorCode::ContractVersionUnsupported
                    | ErrorCode::OutputLimitExceeded
            ),
            "unexpected error: {error}"
        );
    }
}

#[test]
fn retry_is_bounded_to_pretransmission_failures_and_never_retries_ambiguous_calls() {
    let (provider, scripts) = ScriptedProvider::new(vec![
        Script::Failure(
            TransmissionPhase::BeforeTransmission,
            ErrorCode::ExecutionFailed,
        ),
        Script::Events(completed_events(&request())),
    ]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy {
            max_pre_transmission_retries: 1,
        },
    );
    gateway.call(request()).unwrap();
    assert!(scripts.lock().unwrap().is_empty());
    assert_eq!(gateway.attempts().len(), 2);
    assert_eq!(gateway.attempts()[0].outcome, ModelAttemptOutcome::Failed);
    assert_eq!(gateway.budget().provider_calls, 2);

    let (provider, scripts) = ScriptedProvider::new(vec![
        Script::Failure(TransmissionPhase::Ambiguous, ErrorCode::Timeout),
        Script::Events(completed_events(&request())),
    ]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy {
            max_pre_transmission_retries: 3,
        },
    );
    assert_eq!(
        gateway.call(request()).unwrap_err().code(),
        ErrorCode::Timeout
    );
    assert_eq!(
        scripts.lock().unwrap().len(),
        1,
        "ambiguous call was blindly retried"
    );
    assert_eq!(gateway.attempts().len(), 1);
    assert_eq!(
        gateway.attempts()[0].outcome,
        ModelAttemptOutcome::Unresolved
    );
}

#[test]
fn attempt_audit_preserves_the_callers_attempt_and_retry_offset() {
    let mut attempted_request = request();
    attempted_request.attempt = 7;
    attempted_request = attempted_request.seal().unwrap();
    let (provider, _) = ScriptedProvider::new(vec![
        Script::Failure(
            TransmissionPhase::BeforeTransmission,
            ErrorCode::ExecutionFailed,
        ),
        Script::Events(completed_events(&attempted_request)),
    ]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy {
            max_pre_transmission_retries: 1,
        },
    );
    gateway.call(attempted_request).unwrap();
    assert_eq!(
        gateway
            .attempts()
            .iter()
            .map(|record| record.attempt)
            .collect::<Vec<_>>(),
        [7, 8]
    );
}

#[test]
fn token_time_call_and_monetary_budgets_fail_before_or_stop_new_calls() {
    let mut configuration = bound_configuration();
    configuration.budgets.max_output_tokens = 10;
    configuration = configuration.seal().unwrap();
    let (provider, scripts) = ScriptedProvider::new(vec![]);
    let mut gateway = gateway_with(provider, configuration, grant(), RetryPolicy::none());
    assert_eq!(
        gateway.call(request()).unwrap_err().code(),
        ErrorCode::BudgetExhausted
    );
    assert!(scripts.lock().unwrap().is_empty());

    let mut configuration = bound_configuration();
    configuration.budgets.max_provider_calls = 1;
    configuration = configuration.seal().unwrap();
    let (provider, _) = ScriptedProvider::new(vec![Script::Events(completed_events(&request()))]);
    let mut gateway = gateway_with(provider, configuration, grant(), RetryPolicy::none());
    gateway.call(request()).unwrap();
    assert_eq!(
        gateway.call(request()).unwrap_err().code(),
        ErrorCode::BudgetExhausted
    );

    let mut unpriced = profile();
    unpriced.price = None;
    unpriced = unpriced.seal().unwrap();
    let mut configuration = bound_configuration();
    configuration.provider_profile_hash = unpriced.content_hash.clone();
    configuration = configuration.seal().unwrap();
    let (mut provider, _) = ScriptedProvider::new(vec![]);
    provider.profile = unpriced;
    assert!(
        ModelGateway::new(
            Box::new(provider),
            configuration,
            grant(),
            policy(),
            RetryPolicy::none()
        )
        .is_err()
    );
}

#[test]
fn unknown_usage_and_price_are_explicit_without_a_monetary_cap() {
    let mut unpriced = profile();
    unpriced.price = None;
    unpriced = unpriced.seal().unwrap();
    let mut configuration = bound_configuration();
    configuration.provider_profile_hash = unpriced.content_hash.clone();
    configuration.budgets.max_cost_micro_usd = None;
    configuration = configuration.seal().unwrap();
    let mut events = completed_events(&request());
    events[2].data["usage"] = json!({"input_tokens": null, "output_tokens": null});
    let unpriced_hash = unpriced.content_hash.clone();
    let (mut provider, _) = ScriptedProvider::new(vec![Script::Events(events)]);
    provider.profile = unpriced;
    let mut gateway = gateway_with(provider, configuration, grant(), RetryPolicy::none());
    let mut unpriced_request = request();
    unpriced_request.provider_profile_hash = unpriced_hash;
    unpriced_request = unpriced_request.seal().unwrap();
    let result = gateway.call(unpriced_request).unwrap();
    assert_eq!(result.usage.status, UsageStatus::Unknown);
    assert_eq!(result.usage.cost_micro_usd, None);
    assert_eq!(result.usage.currency, None);
    assert!(result.usage.unknown_reason.is_some());
}

#[test]
fn provisional_events_reach_observers_only_after_a_valid_completed_result() {
    let incomplete = completed_events(&request())[..2].to_vec();
    let (provider, _) = ScriptedProvider::new(vec![Script::Events(incomplete)]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    let mut observed = Vec::new();
    let error = gateway
        .call_with_events(request(), |event| observed.push(event.sequence))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);
    assert!(observed.is_empty());

    let (provider, _) = ScriptedProvider::new(vec![Script::Events(completed_events(&request()))]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    let mut observed = Vec::new();
    gateway
        .call_with_events(request(), |event| observed.push(event.sequence))
        .unwrap();
    assert_eq!(observed, [1, 2, 3]);
}

#[test]
fn remaining_run_time_must_contain_the_full_attempt_timeout() {
    let mut configuration = bound_configuration();
    configuration.budgets.max_elapsed_seconds = 1;
    configuration = configuration.seal().unwrap();
    let (provider, scripts) = ScriptedProvider::new(vec![]);
    let mut gateway = gateway_with(provider, configuration, grant(), RetryPolicy::none());
    assert_eq!(
        gateway.call(request()).unwrap_err().code(),
        ErrorCode::BudgetExhausted
    );
    assert!(scripts.lock().unwrap().is_empty());
}

#[test]
fn model_result_json_requires_exact_major_fields_and_valid_content_hash() {
    let (provider, _) = ScriptedProvider::new(vec![Script::Events(completed_events(&request()))]);
    let mut gateway = gateway_with(
        provider,
        bound_configuration(),
        grant(),
        RetryPolicy::none(),
    );
    let result = gateway.call(request()).unwrap();
    let encoded = serde_json::to_string(&result).unwrap();
    assert_eq!(ModelResult::from_json(&encoded).unwrap(), result);

    let mut value = serde_json::to_value(&result).unwrap();
    value["schema_version"] = Value::String("2.0".into());
    assert_eq!(
        ModelResult::from_json(&value.to_string())
            .unwrap_err()
            .code(),
        ErrorCode::ContractVersionUnsupported
    );
    let mut value = serde_json::to_value(&result).unwrap();
    value.as_object_mut().unwrap().remove("structured_output");
    assert_eq!(
        ModelResult::from_json(&value.to_string())
            .unwrap_err()
            .code(),
        ErrorCode::ContractValidationFailed
    );
    let mut value = serde_json::to_value(&result).unwrap();
    value["unexpected"] = Value::Bool(true);
    assert!(ModelResult::from_json(&value.to_string()).is_err());
}
