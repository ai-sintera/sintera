use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sintera_domain::OffsetDateTime;
use sintera_model_gateway::{
    DisclosureGrant, ErrorCode, ExecutionPolicy, InputRole, InputSource, InputSourceKind,
    ModelError, ModelGateway, ModelInput, ModelRequest, ModelResult, ModelRole, ProviderProfile,
    RetryPolicy, RunConfiguration,
};
use sintera_openai_provider::OpenAIProvider;

const MAX_CONFIGURATION_BYTES: u64 = 1024 * 1024;
const MAX_SMOKE_BRIEF_CHARS: usize = 512;
const MAX_SMOKE_OUTPUT_TOKENS: u64 = 64;
const MAX_SMOKE_INPUT_TOKENS: u64 = 4096;
const MAX_SMOKE_ELAPSED_SECONDS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderSelection {
    /// The pre-existing explicitly selected MVP fixture path.
    DeterministicFixture,
    /// The production provider for explicit iterative and trusted-evaluator run composition.
    OpenAi { configuration: PathBuf },
}

#[derive(Debug, Clone)]
pub struct RealProviderDocuments {
    pub configuration: RunConfiguration,
    pub profile: ProviderProfile,
    pub disclosure_grant: DisclosureGrant,
    pub execution_policy: ExecutionPolicy,
}

impl RealProviderDocuments {
    /// Load one run configuration and its three reviewed sibling documents. Only a nonsecret
    /// `env:OPENAI_API_KEY` reference is present; no environment value is read by this function.
    pub fn load(configuration_path: impl AsRef<Path>) -> Result<Self, ModelError> {
        let configuration_path = configuration_path.as_ref();
        let root = configuration_path
            .parent()
            .unwrap_or_else(|| Path::new("."));
        let configuration = RunConfiguration::from_json(&read_configuration(configuration_path)?)?;
        let profile =
            ProviderProfile::from_json(&read_configuration(&root.join("provider-profile.json"))?)?;
        let disclosure_grant =
            DisclosureGrant::from_json(&read_configuration(&root.join("disclosure-grant.json"))?)?;
        let execution_policy =
            ExecutionPolicy::from_json(&read_configuration(&root.join("execution-policy.json"))?)?;
        Ok(Self {
            configuration,
            profile,
            disclosure_grant,
            execution_policy,
        })
    }
}

pub fn compose_real_model_gateway(
    documents: &RealProviderDocuments,
) -> Result<ModelGateway, ModelError> {
    let provider = OpenAIProvider::new(
        documents.profile.clone(),
        documents.configuration.credential_reference.clone(),
        documents.disclosure_grant.clone(),
        documents.execution_policy.clone(),
    )?;
    ModelGateway::new(
        Box::new(provider),
        documents.configuration.clone(),
        documents.disclosure_grant.clone(),
        documents.execution_policy.clone(),
        RetryPolicy::default(),
    )
}

/// Presence of this value is an explicit, exact-configuration live authorization, not an ambient flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveSmokeAuthorization {
    pub configuration_hash: String,
    pub max_cost_micro_usd: u64,
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct RealProviderSmokeRequest {
    pub configuration_path: PathBuf,
    pub brief: String,
    pub base_revision: String,
    pub authorization: LiveSmokeAuthorization,
}

/// Perform the separately authorized G1 smoke call through the same public composition used by run.
/// The test profile must limit execution to one call, 4,096 input tokens, 64 output tokens, 60 seconds,
/// and an authorization-bounded monetary cap. No fixture provider is present in this path.
pub fn smoke_real_provider(request: RealProviderSmokeRequest) -> Result<ModelResult, ModelError> {
    let documents = RealProviderDocuments::load(&request.configuration_path)?;
    let configuration = &documents.configuration;
    let authorization = &request.authorization;
    if authorization.configuration_hash != configuration.content_hash
        || authorization.expires_at <= OffsetDateTime::now_utc()
    {
        return Err(ModelError::new(
            ErrorCode::LiveEvaluationUnauthorized,
            "live smoke authorization does not match the exact configuration or has expired",
        ));
    }
    let budgets = &configuration.budgets;
    if authorization.max_cost_micro_usd == 0
        || budgets
            .max_cost_micro_usd
            .is_none_or(|limit| limit > authorization.max_cost_micro_usd)
        || budgets.max_provider_calls != 1
        || budgets.max_input_tokens > MAX_SMOKE_INPUT_TOKENS
        || budgets.max_output_tokens > MAX_SMOKE_OUTPUT_TOKENS
        || budgets.max_elapsed_seconds > MAX_SMOKE_ELAPSED_SECONDS
        || request.brief.trim().is_empty()
        || request.brief.chars().count() > MAX_SMOKE_BRIEF_CHARS
    {
        return Err(ModelError::new(
            ErrorCode::LiveEvaluationUnauthorized,
            "live smoke requires a nonempty short brief and the declared minimal priced budgets",
        ));
    }
    let request = ModelRequest {
        schema_version: "1.0".to_owned(),
        request_id: format!("{}:provider-smoke", configuration.run_id),
        run_id: configuration.run_id.clone(),
        task_id: "task-provider-smoke".to_owned(),
        session_id: "session-provider-smoke".to_owned(),
        generation: 1,
        attempt: 1,
        round: 1,
        role: ModelRole::Planner,
        provider_profile_hash: documents.profile.content_hash.clone(),
        model: documents.profile.model.clone(),
        disclosure_grant_hash: documents.disclosure_grant.content_hash.clone(),
        policy_hash: documents.execution_policy.content_hash.clone(),
        base_revision: request.base_revision,
        candidate_revision: None,
        input: vec![ModelInput {
            role: InputRole::User,
            content: request.brief,
            tool_call_id: None,
            tool_calls: None,
            source: InputSource {
                kind: InputSourceKind::Brief,
                path: None,
            },
        }],
        tools: Vec::new(),
        structured_output: None,
        max_output_tokens: budgets.max_output_tokens,
        timeout_ms: budgets.max_elapsed_seconds.saturating_mul(1000).min(30_000),
        request_hash: String::new(),
    }
    .seal()?;
    compose_real_model_gateway(&documents)?.call(request)
}

fn read_configuration(path: &Path) -> Result<String, ModelError> {
    let file = fs::File::open(path).map_err(|_| {
        ModelError::new(
            ErrorCode::ProviderNotConfigured,
            "a required real-provider configuration document is unavailable",
        )
    })?;
    let mut bytes = Vec::with_capacity(8192);
    file.take(MAX_CONFIGURATION_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| {
            ModelError::new(
                ErrorCode::ProviderNotConfigured,
                "a real-provider configuration document could not be read",
            )
        })?;
    if bytes.len() as u64 > MAX_CONFIGURATION_BYTES {
        return Err(ModelError::new(
            ErrorCode::OutputLimitExceeded,
            "real-provider configuration exceeds its byte limit",
        ));
    }
    String::from_utf8(bytes).map_err(|_| ModelError::validation("configuration is not UTF-8 JSON"))
}
