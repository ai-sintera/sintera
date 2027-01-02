//! OpenAI Responses adapter with a fixed origin, disabled redirects/proxies, bounded SSE, and
//! provider-local credential resolution. No wire response or authorization header is persisted.

mod transport;
mod wire;

use std::time::Duration;

use serde_json::{Value, json};
use sintera_model_gateway::{
    DisclosureGrant, ErrorCode, ExecutionPolicy, GatewayResult, InputRole, ModelError,
    ModelProvider, ModelRequest, OPENAI_CREDENTIAL_REFERENCE, OPENAI_ENDPOINT, ProviderError,
    ProviderProfile, enforce_disclosure, preflight_schema,
};
use transport::{HttpRequest, ReqwestTransport, Transport};

#[derive(Debug)]
enum CredentialSource {
    Environment,
    #[cfg(test)]
    Test(Option<String>),
}

/// The concrete production provider. Its debug representation never includes credential material.
pub struct OpenAIProvider {
    profile: ProviderProfile,
    disclosure_grant: DisclosureGrant,
    execution_policy: ExecutionPolicy,
    credential_reference: String,
    transport: Box<dyn Transport>,
    credential_source: CredentialSource,
}

impl std::fmt::Debug for OpenAIProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OpenAIProvider")
            .field("profile_id", &self.profile.id)
            .field("endpoint", &OPENAI_ENDPOINT)
            .field("credential_reference", &self.credential_reference)
            .finish_non_exhaustive()
    }
}

impl OpenAIProvider {
    pub fn new(
        profile: ProviderProfile,
        credential_reference: impl Into<String>,
        disclosure_grant: DisclosureGrant,
        execution_policy: ExecutionPolicy,
    ) -> GatewayResult<Self> {
        let credential_reference = credential_reference.into();
        profile.validate()?;
        disclosure_grant.validate()?;
        execution_policy.validate()?;
        if credential_reference != OPENAI_CREDENTIAL_REFERENCE {
            return Err(ModelError::new(
                ErrorCode::CredentialBoundaryViolation,
                "only the approved env:OPENAI_API_KEY secret reference is supported",
            ));
        }
        let transport = ReqwestTransport::new().map_err(|error| error.error)?;
        Ok(Self {
            profile,
            disclosure_grant,
            execution_policy,
            credential_reference,
            transport: Box::new(transport),
            credential_source: CredentialSource::Environment,
        })
    }

    #[cfg(test)]
    fn with_transport_for_test(
        profile: ProviderProfile,
        disclosure_grant: DisclosureGrant,
        execution_policy: ExecutionPolicy,
        transport: impl Transport + 'static,
        credential: Option<&str>,
    ) -> Self {
        profile.validate().unwrap();
        disclosure_grant.validate().unwrap();
        execution_policy.validate().unwrap();
        Self {
            profile,
            disclosure_grant,
            execution_policy,
            credential_reference: OPENAI_CREDENTIAL_REFERENCE.to_owned(),
            transport: Box::new(transport),
            credential_source: CredentialSource::Test(credential.map(str::to_owned)),
        }
    }

    fn resolve_credential(&self) -> Result<String, ProviderError> {
        let credential = match &self.credential_source {
            CredentialSource::Environment => std::env::var("OPENAI_API_KEY").map_err(|_| {
                ProviderError::before_transmission(ModelError::new(
                    ErrorCode::ProviderNotConfigured,
                    "OPENAI_API_KEY is not available to the provider boundary",
                ))
            })?,
            #[cfg(test)]
            CredentialSource::Test(credential) => credential.clone().ok_or_else(|| {
                ProviderError::before_transmission(ModelError::new(
                    ErrorCode::ProviderNotConfigured,
                    "provider credential is unavailable",
                ))
            })?,
        };
        if credential.is_empty()
            || credential.len() > 512
            || !credential.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
        {
            return Err(ProviderError::before_transmission(ModelError::new(
                ErrorCode::CredentialBoundaryViolation,
                "provider credential is empty or invalid for an Authorization header",
            )));
        }
        Ok(credential)
    }
}

impl ModelProvider for OpenAIProvider {
    fn profile(&self) -> &ProviderProfile {
        &self.profile
    }

    fn stream(
        &self,
        request: &ModelRequest,
        sink: &mut dyn FnMut(sintera_model_gateway::ModelEvent) -> GatewayResult<()>,
    ) -> Result<(), ProviderError> {
        request
            .validate()
            .map_err(ProviderError::before_transmission)?;
        if request.provider_profile_hash != self.profile.content_hash
            || request.model != self.profile.model
            || request.disclosure_grant_hash != self.disclosure_grant.content_hash
            || request.policy_hash != self.execution_policy.content_hash
        {
            return Err(ProviderError::before_transmission(ModelError::validation(
                "request does not match the concrete provider profile, disclosure grant, or policy",
            )));
        }
        enforce_disclosure(request, &self.disclosure_grant, &self.execution_policy)
            .map_err(ProviderError::before_transmission)?;
        let body = build_request_body(request).map_err(ProviderError::before_transmission)?;
        let credential = self.resolve_credential()?;
        if body.to_string().contains(&credential) {
            return Err(ProviderError::before_transmission(ModelError::new(
                ErrorCode::CredentialBoundaryViolation,
                "provider credential was present in outbound content; request was not sent",
            )));
        }
        let reader = self
            .transport
            .send(HttpRequest {
                endpoint: OPENAI_ENDPOINT,
                authorization: format!("Bearer {credential}"),
                body,
                timeout: Duration::from_millis(request.timeout_ms),
            })
            .map_err(|error| error.into_provider_error("provider HTTP request failed"))?;
        let mut events = Vec::new();
        wire::parse_sse(reader, request, &credential, &mut |event| {
            events.push(event);
            Ok(())
        })?;
        // Provisional deltas stay inside the credential-owning adapter until terminal validation and
        // reflection checks complete. No failed stream can leak secret-bearing events to a logger.
        for event in events {
            sink(event).map_err(ProviderError::ambiguous)?;
        }
        Ok(())
    }
}

pub(crate) fn build_request_body(request: &ModelRequest) -> GatewayResult<Value> {
    let mut input_items = Vec::new();
    for input in &request.input {
        if input.role == InputRole::Tool {
            let call_id = input.tool_call_id.as_deref().ok_or_else(|| {
                ModelError::validation("tool continuation is missing tool_call_id")
            })?;
            input_items.push(json!({
                "type": "function_call_output",
                "call_id": call_id,
                "output": input.content
            }));
            continue;
        }
        let (role, content_type) = match input.role {
            InputRole::System => ("system", "input_text"),
            InputRole::User => ("user", "input_text"),
            InputRole::Assistant => ("assistant", "output_text"),
            InputRole::Tool => unreachable!("tool input was handled above"),
        };
        if !input.content.is_empty() || input.tool_calls.is_none() {
            input_items.push(json!({
                "role": role,
                "content": [{"type": content_type, "text": input.content}]
            }));
        }
        if let Some(calls) = &input.tool_calls {
            for call in calls {
                input_items.push(json!({
                    "type": "function_call",
                    "call_id": call.call_id,
                    "name": call.name,
                    "arguments": serde_json::to_string(&call.arguments).map_err(|_| {
                        ModelError::validation("continued tool arguments cannot be serialized")
                    })?
                }));
            }
        }
    }
    let tools = request
        .tools
        .iter()
        .map(|tool| {
            preflight_schema(&tool.input_schema)?;
            Ok(json!({
                "type": "function",
                "name": tool.name,
                "description": "Sintera native tool; arguments require independent policy evaluation.",
                "parameters": tool.input_schema,
                "strict": true
            }))
        })
        .collect::<GatewayResult<Vec<_>>>()?;
    let mut body = json!({
        "model": request.model,
        "input": input_items,
        "stream": true,
        "store": false,
        "max_output_tokens": request.max_output_tokens
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools);
        body["tool_choice"] = Value::String("auto".to_owned());
    }
    if let Some(output) = &request.structured_output {
        preflight_schema(&output.schema)?;
        body["text"] = json!({
            "format": {
                "type": "json_schema",
                "name": output.name,
                "schema": output.schema,
                "strict": true
            }
        });
    }
    Ok(body)
}

#[cfg(test)]
mod tests;
