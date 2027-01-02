use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_api::{
    LiveSmokeAuthorization, RealProviderDocuments, RealProviderSmokeRequest,
    compose_real_evaluator_packs, compose_real_model_gateway, smoke_real_provider,
};
use sintera_domain::OffsetDateTime;
use sintera_model_gateway::{
    DisclosureGrant, ErrorCode, ExecutionPolicy, ProviderProfile, RunConfiguration, canonical_hash,
};
use time::format_description::well_known::Rfc3339;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sintera-real-provider-test-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn timestamp(value: &str) -> OffsetDateTime {
    OffsetDateTime::parse(value, &Rfc3339).unwrap()
}

fn sealed(mut value: Value, field: &str) -> Value {
    value[field] = Value::String(String::new());
    let hash = canonical_hash(&value, field).unwrap();
    value[field] = Value::String(hash);
    value
}

fn document_values() -> (Value, Value, Value, Value) {
    let profile = sealed(
        json!({
            "schema_version": "1.0",
            "id": "openai-reviewed-coding-profile",
            "provider": "openai",
            "protocol": "openai_responses_v1",
            "endpoint": "https://api.openai.com/v1/responses",
            "model": "operator-pinned-exact-model-id",
            "capabilities": {"streaming": true, "structured_output": true, "native_tool_calling": true},
            "max_context_tokens": 200000,
            "max_output_tokens": 16384,
            "price": {
                "id": "reviewed-price", "currency": "USD",
                "input_micro_usd_per_million": 1000000,
                "output_micro_usd_per_million": 2000000,
                "source_hash": "01".repeat(32)
            },
            "content_hash": ""
        }),
        "content_hash",
    );
    let grant = sealed(
        json!({
            "schema_version": "1.0",
            "id": "disclosure-run-001",
            "operator": "local-operator",
            "provider_origin": "https://api.openai.com",
            "brief_allowed": true,
            "allowed_paths": [],
            "allowed_data_categories": [],
            "created_at": "2026-01-01T00:00:00Z",
            "expires_at": "2100-01-01T00:00:00Z",
            "content_hash": ""
        }),
        "content_hash",
    );
    let policy = sealed(
        json!({
            "schema_version": "1.0",
            "id": "local-real-execution",
            "version": "1.0.0",
            "filesystem": {"read_roots": ["."], "write_roots": [], "denied_names": [".git", ".env", "credentials.json"]},
            "commands": [],
            "network": {"default": "deny", "provider_origins": ["https://api.openai.com"], "allow_tools": false, "allow_evaluators": false},
            "approvals": {"required_for": [], "max_lifetime_seconds": 300},
            "limits": {"max_file_bytes": 1048576, "max_tool_output_bytes": 65536, "max_tool_calls": 64, "max_command_seconds": 120},
            "retention": {"preserve_candidates": true, "preserve_evidence": true, "disposable_worktree": true},
            "content_hash": ""
        }),
        "content_hash",
    );
    let configuration = sealed(
        json!({
            "schema_version": "1.0",
            "id": "config-run-001",
            "run_id": "run-001",
            "mode": "real",
            "provider_profile_id": profile["id"],
            "provider_profile_hash": profile["content_hash"],
            "credential_reference": "env:OPENAI_API_KEY",
            "evaluator_packs": [{"id": "provider-smoke", "version": "2.0.0", "content_hash": "ab".repeat(32)}],
            "execution_policy_hash": policy["content_hash"],
            "disclosure_grant_hash": grant["content_hash"],
            "budgets": {"max_provider_calls": 1, "max_input_tokens": 4096, "max_output_tokens": 64, "max_elapsed_seconds": 60, "max_cost_micro_usd": 1000, "currency": "USD"},
            "repair": {"max_attempts": 0, "max_no_progress": 0},
            "retention": {"preserve_candidates": true, "preserve_evidence": true, "disposable_worktree": true},
            "created_at": "2027-01-02T00:00:00Z",
            "content_hash": ""
        }),
        "content_hash",
    );
    (configuration, profile, grant, policy)
}

fn documents() -> RealProviderDocuments {
    let (configuration, profile, grant, policy) = document_values();
    RealProviderDocuments {
        configuration: RunConfiguration::from_json(&configuration.to_string()).unwrap(),
        profile: ProviderProfile::from_json(&profile.to_string()).unwrap(),
        disclosure_grant: DisclosureGrant::from_json(&grant.to_string()).unwrap(),
        execution_policy: ExecutionPolicy::from_json(&policy.to_string()).unwrap(),
    }
}

fn write_documents(root: &Path, documents: &RealProviderDocuments) -> PathBuf {
    let configuration = root.join("run-configuration.json");
    fs::write(
        &configuration,
        serde_json::to_vec_pretty(&documents.configuration).unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("provider-profile.json"),
        serde_json::to_vec_pretty(&documents.profile).unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("disclosure-grant.json"),
        serde_json::to_vec_pretty(&documents.disclosure_grant).unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("execution-policy.json"),
        serde_json::to_vec_pretty(&documents.execution_policy).unwrap(),
    )
    .unwrap();
    configuration
}

#[test]
fn public_composition_loads_exact_documents_without_resolving_credentials_or_calling_network() {
    let fixture = Fixture::new();
    let documents = documents();
    let path = write_documents(&fixture.root, &documents);
    let loaded = RealProviderDocuments::load(&path).unwrap();
    let gateway = compose_real_model_gateway(&loaded).unwrap();
    assert_eq!(gateway.profile().provider, "openai");
    assert_eq!(gateway.profile().model, "operator-pinned-exact-model-id");
    assert!(gateway.attempts().is_empty());
}

#[test]
fn capability_and_binding_failures_happen_before_provider_configuration_can_call() {
    let (configuration, mut profile, grant, policy) = document_values();
    profile["capabilities"]["streaming"] = Value::Bool(false);
    profile = sealed(profile, "content_hash");
    let mut configuration = configuration;
    configuration["provider_profile_hash"] = profile["content_hash"].clone();
    configuration = sealed(configuration, "content_hash");
    let documents = RealProviderDocuments {
        configuration: RunConfiguration::from_json(&configuration.to_string()).unwrap(),
        profile: ProviderProfile::from_json(&profile.to_string()).unwrap(),
        disclosure_grant: DisclosureGrant::from_json(&grant.to_string()).unwrap(),
        execution_policy: ExecutionPolicy::from_json(&policy.to_string()).unwrap(),
    };
    assert_eq!(
        compose_real_model_gateway(&documents).unwrap_err().code(),
        ErrorCode::CapabilityUnsupported
    );
}

#[test]
fn live_smoke_requires_exact_unexpired_authorization_and_a_small_priced_budget() {
    let fixture = Fixture::new();
    let documents = documents();
    let path = write_documents(&fixture.root, &documents);
    let request = RealProviderSmokeRequest {
        configuration_path: path,
        brief: "Reply with exactly Done".into(),
        base_revision: "0123456789abcdef0123456789abcdef01234567".into(),
        authorization: LiveSmokeAuthorization {
            configuration_hash: "00".repeat(32),
            max_cost_micro_usd: 1000,
            expires_at: timestamp("2100-01-01T00:00:00Z"),
        },
    };
    let error = smoke_real_provider(request).unwrap_err();
    assert_eq!(error.code(), ErrorCode::LiveEvaluationUnauthorized);
}

#[test]
fn public_run_composition_selects_only_exact_external_content_pinned_packs() {
    let fixture = Fixture::new();
    let repository = fixture.root.join("candidate-repository");
    fs::create_dir_all(&repository).unwrap();
    let mut documents = documents();
    let node = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|directory| directory.join("node"))
        .find(|path| path.is_file())
        .unwrap()
        .canonicalize()
        .unwrap();
    let pack_root = fixture.root.join("evaluator-packs");
    fs::create_dir_all(&pack_root).unwrap();
    let source = pack_root.join("implementation.txt");
    fs::write(&source, "sintera-fixed-process-evaluator-v2\n").unwrap();
    let mut pack = json!({
        "schema_version": "2.0",
        "id": "provider-smoke",
        "version": "2.0.0",
        "project_kind": "node",
        "source_hashes": [{"path": "implementation.txt", "sha256": hex(&Sha256::digest(fs::read(&source).unwrap()))}],
        "checks": [{
            "id": "node-version",
            "kind": "test",
            "executable": node.to_str().unwrap(),
            "executable_sha256": hex(&Sha256::digest(fs::read(node).unwrap())),
            "fixed_arguments": ["--version"],
            "working_directory": ".",
            "environment": {"CI": "true"},
            "timeout_seconds": 20,
            "max_output_bytes": 65536,
            "network": "deny"
        }],
        "capabilities": ["linux", "node"],
        "content_hash": ""
    });
    let mut without_hash = pack.clone();
    without_hash.as_object_mut().unwrap().remove("content_hash");
    let mut hasher = Sha256::new();
    hasher.update(serde_json::to_vec(&without_hash).unwrap());
    let source_bytes = fs::read(&source).unwrap();
    hasher.update((source_bytes.len() as u64).to_be_bytes());
    hasher.update(&source_bytes);
    pack["content_hash"] = Value::String(hex(&hasher.finalize()));
    documents.configuration.evaluator_packs[0].content_hash =
        pack["content_hash"].as_str().unwrap().to_owned();
    documents.configuration = documents.configuration.seal().unwrap();
    let configuration_path = write_documents(&fixture.root, &documents);
    let pack_path = pack_root.join("provider-smoke-2.0.0.json");
    fs::write(&pack_path, serde_json::to_vec_pretty(&pack).unwrap()).unwrap();

    let selected =
        compose_real_evaluator_packs(&configuration_path, &repository, &documents.configuration)
            .unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].id, "provider-smoke");
    assert_eq!(
        selected[0].content_hash,
        pack["content_hash"].as_str().unwrap()
    );

    let mut wrong_reference = documents.configuration.clone();
    wrong_reference.evaluator_packs[0].content_hash = "ab".repeat(32);
    wrong_reference = wrong_reference.seal().unwrap();
    let error = compose_real_evaluator_packs(&configuration_path, &repository, &wrong_reference)
        .unwrap_err();
    assert_eq!(
        error.code,
        sintera_domain::ErrorCode::ContractValidationFailed
    );

    let candidate_configuration = write_documents(&repository, &documents);
    let candidate_packs = repository.join("evaluator-packs");
    fs::create_dir_all(&candidate_packs).unwrap();
    fs::copy(
        &pack_path,
        candidate_packs.join("provider-smoke-2.0.0.json"),
    )
    .unwrap();
    let error = compose_real_evaluator_packs(
        candidate_configuration,
        &repository,
        &documents.configuration,
    )
    .unwrap_err();
    assert_eq!(error.code, sintera_domain::ErrorCode::PolicyDenied);
}

fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 15)]));
    }
    output
}

/// G1 is deliberately excluded from ordinary CI. Run this exact test only after an operator supplies
/// the nonsecret config/authorization paths and makes OPENAI_API_KEY available to the provider process.
#[test]
#[ignore = "separately authorized OpenAI spend; ordinary CI remains offline"]
fn opt_in_real_openai_smoke_through_public_composition() {
    let configuration_path = std::env::var_os("SINTERA_OPENAI_SMOKE_CONFIG")
        .map(PathBuf::from)
        .expect("UNRUN G1: SINTERA_OPENAI_SMOKE_CONFIG is required");
    let authorization_path = std::env::var_os("SINTERA_OPENAI_SMOKE_AUTHORIZATION")
        .map(PathBuf::from)
        .expect("UNRUN G1: SINTERA_OPENAI_SMOKE_AUTHORIZATION is required");
    let bytes = fs::read(authorization_path).expect("live authorization file must be readable");
    let value: Value = serde_json::from_slice(&bytes).expect("live authorization must be JSON");
    let authorization = LiveSmokeAuthorization {
        configuration_hash: value["configuration_hash"]
            .as_str()
            .expect("configuration_hash")
            .to_owned(),
        max_cost_micro_usd: value["max_cost_micro_usd"]
            .as_u64()
            .expect("max_cost_micro_usd"),
        expires_at: timestamp(value["expires_at"].as_str().expect("expires_at")),
    };
    let expected_model = RealProviderDocuments::load(&configuration_path)
        .expect("live provider documents must load")
        .profile
        .model;
    let result = smoke_real_provider(RealProviderSmokeRequest {
        configuration_path,
        brief: "Reply with exactly Done".into(),
        base_revision: "0123456789abcdef0123456789abcdef01234567".into(),
        authorization,
    })
    .expect("authorized real provider smoke failed");
    assert_eq!(result.provider, "openai");
    assert_eq!(result.model, expected_model);
    assert!(result.latency_ms > 0);
    assert!(result.usage.input_tokens.is_some());
    assert!(result.usage.output_tokens.is_some());
    assert!(result.usage.cost_micro_usd.is_some());
    result.validate().unwrap();
}
