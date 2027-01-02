use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sintera_domain::OffsetDateTime;
use sintera_model_gateway::{
    ApprovalPolicy, DisclosureGrant, ErrorCode, ExecutionPolicy, FilesystemPolicy, InputRole,
    InputSource, InputSourceKind, ModelCapabilities, ModelEventType, ModelProvider, ModelRequest,
    ModelRole, NetworkDefault, NetworkPolicy, PriceProfile, ProviderError, ProviderProfile,
    ResourceLimits, RetentionPolicy, StructuredOutput, ToolDefinition, TransmissionPhase,
};

use crate::OpenAIProvider;
use crate::transport::{HttpRequest, Transport, TransportError};

const MODEL: &str = "operator-pinned-exact-model-id";
const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const CANARY: &str = "sintera-openai-test-credential-71c92e";

type FakeResponses = Arc<Mutex<VecDeque<Result<Vec<u8>, TransportError>>>>;

#[derive(Clone)]
struct FakeTransport {
    responses: FakeResponses,
    requests: Arc<Mutex<Vec<HttpRequest>>>,
}

impl FakeTransport {
    fn new(response: &str) -> Self {
        Self {
            responses: Arc::new(Mutex::new(VecDeque::from([Ok(response
                .as_bytes()
                .to_vec())]))),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn failure(error: TransportError) -> Self {
        Self {
            responses: Arc::new(Mutex::new(VecDeque::from([Err(error)]))),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl Transport for FakeTransport {
    fn send(&self, request: HttpRequest) -> Result<Box<dyn std::io::Read>, TransportError> {
        self.requests.lock().unwrap().push(request);
        match self.responses.lock().unwrap().pop_front().unwrap() {
            Ok(response) => Ok(Box::new(Cursor::new(response))),
            Err(error) => Err(error),
        }
    }
}

fn profile() -> ProviderProfile {
    ProviderProfile {
        schema_version: "1.0".into(),
        id: "openai-reviewed-coding-profile".into(),
        provider: "openai".into(),
        protocol: "openai_responses_v1".into(),
        endpoint: "https://api.openai.com/v1/responses".into(),
        model: MODEL.into(),
        capabilities: ModelCapabilities {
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

fn security() -> (DisclosureGrant, ExecutionPolicy) {
    let grant = DisclosureGrant {
        schema_version: "1.0".into(),
        id: "disclosure-run-001".into(),
        operator: "local-operator".into(),
        provider_origin: "https://api.openai.com".into(),
        brief_allowed: true,
        allowed_paths: vec![],
        allowed_data_categories: vec![],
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
    .unwrap();
    let policy = ExecutionPolicy {
        schema_version: "1.0".into(),
        id: "local-real-execution".into(),
        version: "1.0.0".into(),
        filesystem: FilesystemPolicy {
            read_roots: vec![".".into()],
            write_roots: vec![],
            denied_names: vec![".git".into(), ".env".into(), "credentials.json".into()],
        },
        commands: vec![],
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
    .unwrap();
    (grant, policy)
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
        disclosure_grant_hash: security().0.content_hash,
        policy_hash: security().1.content_hash,
        base_revision: BASE.into(),
        candidate_revision: None,
        input: vec![sintera_model_gateway::ModelInput {
            role: InputRole::User,
            content: "Reply with Done".into(),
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

fn sse(event: &str, data: Value) -> String {
    format!("event: {event}\ndata: {data}\n\n")
}

fn text_stream(text: &str) -> String {
    [
        sse(
            "response.created",
            json!({"response": {"id": "resp_001", "model": MODEL, "status": "in_progress"}}),
        ),
        sse(
            "response.output_text.delta",
            json!({"item_id": "msg_001", "delta": text}),
        ),
        sse(
            "response.completed",
            json!({"response": {
                "id": "resp_001", "model": MODEL, "status": "completed",
                "output": [{"id": "msg_001", "type": "message", "role": "assistant", "content": [{"type": "output_text", "text": text}]}],
                "usage": {"input_tokens": 12, "output_tokens": 3, "input_tokens_details": {"cached_tokens": 0}}
            }}),
        ),
    ]
    .join("")
}

fn provider_with(response: &str) -> (OpenAIProvider, FakeTransport) {
    let transport = FakeTransport::new(response);
    let (grant, policy) = security();
    (
        OpenAIProvider::with_transport_for_test(
            profile(),
            grant,
            policy,
            transport.clone(),
            Some(CANARY),
        ),
        transport,
    )
}

fn collect(
    provider: &OpenAIProvider,
    request: &ModelRequest,
) -> Result<Vec<sintera_model_gateway::ModelEvent>, ProviderError> {
    let mut events = Vec::new();
    let result = provider.stream(request, &mut |event| {
        events.push(event);
        Ok(())
    });
    result.map(|()| events)
}

#[test]
fn responses_request_uses_fixed_origin_streaming_and_credential_only_in_authorization() {
    let (provider, transport) = provider_with(&text_stream("Done"));
    let events = collect(&provider, &request()).unwrap();
    assert_eq!(events[0].event_type, ModelEventType::Created);
    assert_eq!(events[1].event_type, ModelEventType::TextDelta);
    assert_eq!(events[1].data["delta"], "Done");
    assert_eq!(events[2].event_type, ModelEventType::Completed);
    assert_eq!(events[2].data["usage"]["input_tokens"], 12);

    let requests = transport.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.endpoint, "https://api.openai.com/v1/responses");
    assert_eq!(request.authorization, format!("Bearer {CANARY}"));
    assert_eq!(request.body["model"], MODEL);
    assert_eq!(request.body["stream"], true);
    assert_eq!(request.body["store"], false);
    assert_eq!(request.body["input"][0]["role"], "user");
    assert_eq!(
        request.body["input"][0]["content"][0]["text"],
        "Reply with Done"
    );
    assert!(!request.body.to_string().contains(CANARY));
    assert!(!format!("{provider:?}").contains(CANARY));
}

#[test]
fn structured_output_and_function_tools_use_strict_openai_contracts() {
    let mut structured = request();
    structured.structured_output = Some(StructuredOutput {
        name: "review".into(),
        schema: json!({"type":"object","additionalProperties":false,"required":["summary"],"properties":{"summary":{"type":"string"}}}),
    });
    structured = structured.seal().unwrap();
    let (provider, transport) = provider_with(&text_stream("{\"summary\":\"ok\"}"));
    collect(&provider, &structured).unwrap();
    let requests = transport.requests.lock().unwrap();
    assert_eq!(requests[0].body["text"]["format"]["type"], "json_schema");
    assert_eq!(requests[0].body["text"]["format"]["strict"], true);
    assert_eq!(requests[0].body["text"]["format"]["name"], "review");
    drop(requests);

    let mut tools = request();
    tools.tools = vec![ToolDefinition {
        name: "read".into(),
        contract_version: "1.0".into(),
        input_schema: json!({"type":"object","additionalProperties":false,"required":["path"],"properties":{"path":{"type":"string"}}}),
    }];
    tools = tools.seal().unwrap();
    let stream = concat!(
        "event: response.created\n",
        "data: {\"response\":{\"id\":\"resp_tool\",\"model\":\"operator-pinned-exact-model-id\"}}\n\n",
        "event: response.output_item.added\n",
        "data: {\"item\":{\"id\":\"fc_001\",\"type\":\"function_call\",\"call_id\":\"call_001\",\"name\":\"read\",\"arguments\":\"\"}}\n\n",
        "event: response.function_call_arguments.delta\n",
        "data: {\"item_id\":\"fc_001\",\"delta\":\"{\\\"path\\\":\"}\n\n",
        "event: response.function_call_arguments.delta\n",
        "data: {\"item_id\":\"fc_001\",\"delta\":\"\\\"src/lib.rs\\\"}\"}\n\n",
        "event: response.function_call_arguments.done\n",
        "data: {\"item_id\":\"fc_001\",\"arguments\":\"{\\\"path\\\":\\\"src/lib.rs\\\"}\"}\n\n",
        "event: response.completed\n",
        "data: {\"response\":{\"id\":\"resp_tool\",\"model\":\"operator-pinned-exact-model-id\",\"status\":\"completed\",\"output\":[{\"id\":\"fc_001\",\"type\":\"function_call\",\"call_id\":\"call_001\",\"name\":\"read\",\"arguments\":\"{\\\"path\\\":\\\"src/lib.rs\\\"}\"}],\"usage\":{\"input_tokens\":20,\"output_tokens\":5}}}\n\n"
    );
    let (provider, transport) = provider_with(stream);
    let events = collect(&provider, &tools).unwrap();
    assert!(
        events
            .iter()
            .any(|event| event.event_type == ModelEventType::ToolCallDelta
                && event.data["call_id"] == "call_001")
    );
    assert!(
        events
            .iter()
            .any(|event| event.event_type == ModelEventType::ToolCallDone)
    );
    assert_eq!(events.last().unwrap().event_type, ModelEventType::Completed);
    let requests = transport.requests.lock().unwrap();
    assert_eq!(requests[0].body["tools"][0]["type"], "function");
    assert_eq!(requests[0].body["tools"][0]["name"], "read");
    assert_eq!(requests[0].body["tools"][0]["strict"], true);
}

#[test]
fn malformed_unknown_interrupted_and_failed_streams_are_explicit_errors() {
    let cases = [
        "not-an-sse-response",
        "event: response.created\ndata: {not-json}\n\n",
        "event: response.unknown_future\ndata: {}\n\n",
        "event: response.created\ndata: {\"response\":{\"id\":\"resp_001\",\"model\":\"operator-pinned-exact-model-id\"}}\n\n",
        "event: response.created\ndata: {\"response\":{\"id\":\"resp_001\",\"model\":\"operator-pinned-exact-model-id\"}}\n\nevent: response.failed\ndata: {\"response\":{\"error\":{\"message\":\"secret provider body\"}}}\n\n",
        "event: response.created\ndata: {\"response\":{\"id\":\"resp_001\",\"model\":\"operator-pinned-exact-model-id\"}}\n\nevent: response.incomplete\ndata: {\"response\":{\"status\":\"incomplete\"}}\n\n",
        "event: response.created\ndata: {\"response\":{\"id\":\"resp_001\",\"model\":\"operator-pinned-exact-model-id\"}}\n\nevent: error\ndata: {\"error\":{\"message\":\"secret provider body\"}}\n\n",
    ];
    for stream in cases {
        let (provider, _) = provider_with(stream);
        let error = collect(&provider, &request()).unwrap_err();
        assert!(
            matches!(
                error.error.code(),
                ErrorCode::ContractValidationFailed | ErrorCode::ExecutionFailed
            ),
            "unexpected error for {stream:?}: {error:?}"
        );
        assert!(!error.error.message().contains("secret provider body"));
    }
}

#[test]
fn terminal_output_must_match_validated_deltas() {
    let mut stream = text_stream("safe");
    stream = stream.replace("\"text\":\"safe\"", "\"text\":\"substituted\"");
    let (provider, _) = provider_with(&stream);
    assert_eq!(
        collect(&provider, &request()).unwrap_err().error.code(),
        ErrorCode::ContractValidationFailed
    );

    let duplicate_terminal = format!(
        "{}{}",
        text_stream("Done"),
        "event: response.completed\ndata: {\"response\":{\"id\":\"resp_001\",\"model\":\"operator-pinned-exact-model-id\",\"output\":[],\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n"
    );
    let (provider, _) = provider_with(&duplicate_terminal);
    assert!(collect(&provider, &request()).is_err());
}

#[test]
fn credential_reflection_including_split_deltas_never_completes_or_enters_errors() {
    let split = CANARY.split_at(CANARY.len() / 2);
    let stream = concat!(
        "event: response.created\n",
        "data: {\"response\":{\"id\":\"resp_secret\",\"model\":\"operator-pinned-exact-model-id\"}}\n\n",
        "event: response.output_text.delta\n",
        "data: {\"item_id\":\"msg_001\",\"delta\":\"first-half\"}\n\n",
        "event: response.output_text.delta\n",
        "data: {\"item_id\":\"msg_001\",\"delta\":\"second-half\"}\n\n",
        "event: response.completed\n",
        "data: {\"response\":{\"id\":\"resp_secret\",\"model\":\"operator-pinned-exact-model-id\",\"status\":\"completed\",\"output\":[{\"id\":\"msg_001\",\"type\":\"message\",\"content\":[{\"type\":\"output_text\",\"text\":\"full-secret\"}]}],\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n"
    ).replace("first-half", split.0).replace("second-half", split.1).replace("full-secret", CANARY);
    let (provider, _) = provider_with(&stream);
    let mut observed = Vec::new();
    let error = provider
        .stream(&request(), &mut |event| {
            observed.push(event.event_type);
            Ok(())
        })
        .unwrap_err();
    assert_eq!(
        error.error.code(),
        ErrorCode::CredentialBoundaryViolation,
        "{error:?}"
    );
    assert!(
        observed.is_empty(),
        "provisional credential deltas escaped the adapter"
    );
    assert!(!error.error.message().contains(CANARY));

    let transport = FakeTransport::new("");
    let missing = OpenAIProvider::with_transport_for_test(
        profile(),
        security().0,
        security().1,
        transport.clone(),
        None,
    );
    let error = collect(&missing, &request()).unwrap_err();
    assert_eq!(error.error.code(), ErrorCode::ProviderNotConfigured);
    assert!(transport.requests.lock().unwrap().is_empty());
}

#[test]
fn direct_adapter_calls_cannot_bypass_disclosure_or_policy_identity() {
    let (mut grant, policy) = security();
    grant.brief_allowed = false;
    grant.allowed_paths = vec!["README.md".into()];
    grant.allowed_data_categories = vec!["documentation".into()];
    let grant = grant.seal().unwrap();
    let transport = FakeTransport::new(&text_stream("must not be sent"));
    let provider = OpenAIProvider::with_transport_for_test(
        profile(),
        grant.clone(),
        policy,
        transport.clone(),
        Some(CANARY),
    );
    let mut denied = request();
    denied.disclosure_grant_hash = grant.content_hash;
    let denied = denied.seal().unwrap();
    let error = collect(&provider, &denied).unwrap_err();
    assert_eq!(error.error.code(), ErrorCode::DisclosureDenied);
    assert_eq!(error.phase, TransmissionPhase::BeforeTransmission);
    assert!(transport.requests.lock().unwrap().is_empty());
}

#[test]
fn transport_retry_classification_never_treats_post_transmission_errors_as_safe() {
    let transport = FakeTransport::failure(TransportError::new(
        ErrorCode::ExecutionFailed,
        TransmissionPhase::BeforeTransmission,
    ));
    let provider = OpenAIProvider::with_transport_for_test(
        profile(),
        security().0,
        security().1,
        transport,
        Some(CANARY),
    );
    assert_eq!(
        collect(&provider, &request()).unwrap_err().phase,
        TransmissionPhase::BeforeTransmission
    );

    let transport = FakeTransport::failure(TransportError::new(
        ErrorCode::Timeout,
        TransmissionPhase::Ambiguous,
    ));
    let provider = OpenAIProvider::with_transport_for_test(
        profile(),
        security().0,
        security().1,
        transport,
        Some(CANARY),
    );
    assert_eq!(
        collect(&provider, &request()).unwrap_err().phase,
        TransmissionPhase::Ambiguous
    );
}

#[test]
fn stream_size_is_bounded_before_unlimited_allocation() {
    let flood = format!(
        "event: response.output_text.delta\ndata: {{\"delta\":\"{}\"}}\n\n",
        "x".repeat(300_000)
    );
    let (provider, _) = provider_with(&flood);
    assert_eq!(
        collect(&provider, &request()).unwrap_err().error.code(),
        ErrorCode::OutputLimitExceeded
    );
}

#[test]
fn continued_round_uses_native_function_call_and_matching_output_identities() {
    let (mut grant, policy) = security();
    grant.allowed_data_categories = vec!["tool_output".into()];
    grant.allowed_paths = vec!["src/".into()];
    let grant = grant.seal().unwrap();
    let transport = FakeTransport::new(&text_stream("Done"));
    let provider = OpenAIProvider::with_transport_for_test(
        profile(),
        grant.clone(),
        policy,
        transport.clone(),
        Some(CANARY),
    );
    let mut continued = request();
    continued.round = 2;
    continued.disclosure_grant_hash = grant.content_hash;
    continued.input = vec![
        sintera_model_gateway::ModelInput {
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
        sintera_model_gateway::ModelInput {
            role: InputRole::Tool,
            content: "fn main() {}".into(),
            tool_call_id: Some("call_001".into()),
            tool_calls: None,
            source: InputSource {
                kind: InputSourceKind::ToolResult,
                path: Some("src/lib.rs".into()),
            },
        },
    ];
    continued.tools = vec![ToolDefinition {
        name: "read".into(),
        contract_version: "1.0".into(),
        input_schema: json!({"type":"object","additionalProperties":false,"required":["path"],"properties":{"path":{"type":"string"}}}),
    }];
    let continued = continued.seal().unwrap();
    collect(&provider, &continued).unwrap();
    let requests = transport.requests.lock().unwrap();
    let input = requests[0].body["input"].as_array().unwrap();
    assert_eq!(input[0]["type"], "function_call");
    assert_eq!(input[0]["call_id"], "call_001");
    assert_eq!(input[0]["name"], "read");
    assert_eq!(input[0]["arguments"], "{\"path\":\"src/lib.rs\"}");
    assert_eq!(input[1]["type"], "function_call_output");
    assert_eq!(input[1]["call_id"], "call_001");
    assert_eq!(input[1]["output"], "fn main() {}");
    drop(requests);

    let mut mismatched = continued.clone();
    mismatched.input[1].tool_call_id = Some("call_other".into());
    assert!(mismatched.seal().is_err());
    let mut unanswered = continued;
    unanswered.input.pop();
    assert!(unanswered.seal().is_err());
}

#[test]
fn request_json_does_not_gain_endpoint_proxy_or_secret_fields() {
    let body = crate::build_request_body(&request()).unwrap();
    let keys = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>();
    for forbidden in [
        "endpoint",
        "url",
        "proxy",
        "redirect",
        "credential",
        "authorization",
    ] {
        assert!(!keys.contains(&forbidden));
    }
    let encoded = serde_json::to_string(&body).unwrap();
    assert!(!encoded.contains("https://"));
    assert!(!encoded.contains(CANARY));
    let _: Value = body;
}
