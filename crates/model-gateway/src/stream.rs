use std::collections::BTreeMap;

use serde_json::Value;
use sintera_domain::OffsetDateTime;

use crate::{
    AssistantMessage, CanonicalToolCall, ErrorCode, GatewayResult, ModelError, ModelEvent,
    ModelEventType, ModelRequest, ModelResult, ModelRole, ModelUsage, PriceProfile,
    ProviderProfile, StopReason, StructuredOutput, UsageStatus, validate_instance,
};

const MAX_STREAM_BYTES: usize = 2 * 1024 * 1024;
const MAX_EVENT_BYTES: usize = 256 * 1024;
const MAX_EVENTS: u64 = 4096;
const MAX_TEXT_ITEMS: usize = 64;
const MAX_TOOL_CALLS: usize = 16;

#[derive(Debug)]
struct ToolState {
    name: String,
    arguments: String,
    done: bool,
}

#[derive(Debug)]
pub(crate) struct StreamNormalizer {
    expected_sequence: u64,
    response_id: Option<String>,
    response_model: Option<String>,
    text: Vec<(String, String)>,
    tools: BTreeMap<String, ToolState>,
    terminal: Option<ModelEventType>,
    usage: Option<(Option<u64>, Option<u64>)>,
    bytes: usize,
}

impl StreamNormalizer {
    pub(crate) const fn new() -> Self {
        Self {
            expected_sequence: 1,
            response_id: None,
            response_model: None,
            text: Vec::new(),
            tools: BTreeMap::new(),
            terminal: None,
            usage: None,
            bytes: 0,
        }
    }

    pub(crate) fn push(&mut self, request: &ModelRequest, event: ModelEvent) -> GatewayResult<()> {
        event.validate()?;
        if event.request_id != request.request_id {
            return Err(ModelError::validation(
                "stream event request identity does not match",
            ));
        }
        if event.sequence != self.expected_sequence || self.terminal.is_some() {
            return Err(ModelError::validation(
                "stream events are reordered, duplicated, or follow a terminal event",
            ));
        }
        if self.expected_sequence > MAX_EVENTS {
            return Err(ModelError::new(
                ErrorCode::OutputLimitExceeded,
                "provider stream exceeds its event limit",
            ));
        }
        let event_bytes = serde_json::to_vec(&event.data)
            .map_err(|_| ModelError::validation("stream event data cannot be serialized"))?
            .len();
        if event_bytes > MAX_EVENT_BYTES
            || self.bytes.saturating_add(event_bytes) > MAX_STREAM_BYTES
        {
            return Err(ModelError::new(
                ErrorCode::OutputLimitExceeded,
                "provider stream exceeds its bounded byte budget",
            ));
        }
        self.bytes += event_bytes;
        self.expected_sequence += 1;

        match event.event_type {
            ModelEventType::Created => {
                if self.response_id.is_some() || self.expected_sequence != 2 {
                    return Err(ModelError::validation(
                        "stream must begin with exactly one created event",
                    ));
                }
                exact_fields(&event.data, &["response_id", "model"])?;
                self.response_id = Some(required_string(&event.data, "response_id")?.to_owned());
                self.response_model = Some(required_string(&event.data, "model")?.to_owned());
            }
            ModelEventType::TextDelta => {
                self.require_created()?;
                exact_fields(&event.data, &["item_id", "delta"])?;
                let item_id = required_string(&event.data, "item_id")?;
                let delta = required_string(&event.data, "delta")?;
                let index = if let Some(index) = self
                    .text
                    .iter()
                    .position(|(existing, _)| existing == item_id)
                {
                    index
                } else {
                    if self.text.len() >= MAX_TEXT_ITEMS {
                        return Err(ModelError::new(
                            ErrorCode::OutputLimitExceeded,
                            "provider stream exceeds its message limit",
                        ));
                    }
                    self.text.push((item_id.to_owned(), String::new()));
                    self.text.len() - 1
                };
                let message = &mut self.text[index].1;
                if message
                    .chars()
                    .count()
                    .saturating_add(delta.chars().count())
                    > 262_144
                {
                    return Err(ModelError::new(
                        ErrorCode::OutputLimitExceeded,
                        "provider message exceeds its character limit",
                    ));
                }
                message.push_str(delta);
            }
            ModelEventType::ToolCallDelta => {
                self.require_created()?;
                exact_fields(&event.data, &["call_id", "name", "delta"])?;
                let call_id = required_string(&event.data, "call_id")?;
                let name = required_string(&event.data, "name")?;
                let delta = required_string(&event.data, "delta")?;
                if !self.tools.contains_key(call_id) && self.tools.len() >= MAX_TOOL_CALLS {
                    return Err(ModelError::new(
                        ErrorCode::OutputLimitExceeded,
                        "provider stream exceeds its tool-call limit",
                    ));
                }
                let state = self
                    .tools
                    .entry(call_id.to_owned())
                    .or_insert_with(|| ToolState {
                        name: name.to_owned(),
                        arguments: String::new(),
                        done: false,
                    });
                if state.done || state.name != name {
                    return Err(ModelError::validation(
                        "tool delta is after completion or changes the function name",
                    ));
                }
                if state.arguments.len().saturating_add(delta.len()) > 262_144 {
                    return Err(ModelError::new(
                        ErrorCode::OutputLimitExceeded,
                        "tool arguments exceed their byte limit",
                    ));
                }
                state.arguments.push_str(delta);
            }
            ModelEventType::ToolCallDone => {
                self.require_created()?;
                exact_fields(&event.data, &["call_id"])?;
                let call_id = required_string(&event.data, "call_id")?;
                let state = self.tools.get_mut(call_id).ok_or_else(|| {
                    ModelError::validation("tool completion has no matching call delta")
                })?;
                if state.done {
                    return Err(ModelError::validation("tool call completed more than once"));
                }
                state.done = true;
            }
            ModelEventType::Completed => {
                self.require_created()?;
                exact_fields(&event.data, &["response_id", "model", "usage"])?;
                if self.response_id.as_deref() != Some(required_string(&event.data, "response_id")?)
                    || self.response_model.as_deref()
                        != Some(required_string(&event.data, "model")?)
                {
                    return Err(ModelError::validation(
                        "terminal response identity changed mid-stream",
                    ));
                }
                let usage = event
                    .data
                    .get("usage")
                    .and_then(Value::as_object)
                    .ok_or_else(|| ModelError::validation("terminal usage must be an object"))?;
                if usage.len() != 2
                    || !usage.contains_key("input_tokens")
                    || !usage.contains_key("output_tokens")
                {
                    return Err(ModelError::validation(
                        "terminal usage has an invalid shape",
                    ));
                }
                self.usage = Some((
                    optional_u64(usage.get("input_tokens").expect("checked field"))?,
                    optional_u64(usage.get("output_tokens").expect("checked field"))?,
                ));
                self.terminal = Some(ModelEventType::Completed);
            }
            ModelEventType::Failed
            | ModelEventType::Incomplete
            | ModelEventType::Refused
            | ModelEventType::Error => {
                self.require_created()?;
                exact_fields(&event.data, &["reason"])?;
                self.terminal = Some(event.event_type);
            }
        }
        Ok(())
    }

    fn require_created(&self) -> GatewayResult<()> {
        if self.response_id.is_none() {
            return Err(ModelError::validation(
                "stream content arrived before response.created",
            ));
        }
        Ok(())
    }

    pub(crate) fn finish(
        self,
        request: &ModelRequest,
        profile: &ProviderProfile,
        started_at: OffsetDateTime,
        finished_at: OffsetDateTime,
        latency_ms: u64,
    ) -> GatewayResult<ModelResult> {
        let Some(terminal) = self.terminal else {
            return Err(ModelError::validation(
                "provider stream ended without a terminal event",
            ));
        };
        if terminal != ModelEventType::Completed {
            return Err(ModelError::validation(
                "provider returned a refusal, failure, error, or incomplete stream",
            ));
        }
        if self.response_model.as_deref() != Some(request.model.as_str()) {
            return Err(ModelError::validation("provider changed the pinned model"));
        }
        let messages = self
            .text
            .into_iter()
            .map(|(_, content)| AssistantMessage {
                role: "assistant".to_owned(),
                content,
            })
            .collect::<Vec<_>>();
        let mut tool_calls = Vec::new();
        for (call_id, state) in self.tools {
            if !state.done {
                return Err(ModelError::validation(
                    "provider returned an unfinished tool call",
                ));
            }
            let definition = request
                .tools
                .iter()
                .find(|definition| definition.name == state.name)
                .ok_or_else(|| ModelError::validation("provider selected an undeclared tool"))?;
            let arguments: Value = serde_json::from_str(&state.arguments)
                .map_err(|_| ModelError::validation("tool arguments are not valid JSON"))?;
            if !arguments.is_object() {
                return Err(ModelError::validation(
                    "tool arguments must be a JSON object",
                ));
            }
            validate_instance(&definition.input_schema, &arguments)?;
            tool_calls.push(CanonicalToolCall {
                call_id,
                name: state.name,
                arguments,
            });
        }
        if tool_calls.len() > 1 && request.role == ModelRole::Reviewer {
            return Err(ModelError::validation(
                "reviewer response contains multiple tool calls",
            ));
        }
        let structured_output = match &request.structured_output {
            Some(StructuredOutput { schema, .. }) if tool_calls.is_empty() => {
                if messages.len() != 1 {
                    return Err(ModelError::validation(
                        "structured output requires exactly one assistant message",
                    ));
                }
                let output: Value = serde_json::from_str(&messages[0].content)
                    .map_err(|_| ModelError::validation("structured output is not valid JSON"))?;
                if !output.is_object() {
                    return Err(ModelError::validation(
                        "structured output must be a JSON object",
                    ));
                }
                validate_instance(schema, &output)?;
                Some(output)
            }
            Some(_) => None,
            None => None,
        };
        let usage = normalize_usage(self.usage, profile.price.as_ref())?;
        ModelResult {
            schema_version: "1.0".to_owned(),
            request_id: request.request_id.clone(),
            provider: profile.provider.clone(),
            model: request.model.clone(),
            provider_response_id: self.response_id,
            stop_reason: if tool_calls.is_empty() {
                StopReason::Completed
            } else {
                StopReason::ToolUse
            },
            messages,
            tool_calls,
            structured_output,
            usage,
            latency_ms,
            started_at,
            finished_at,
            content_hash: String::new(),
        }
        .seal()
    }
}

fn normalize_usage(
    usage: Option<(Option<u64>, Option<u64>)>,
    price: Option<&PriceProfile>,
) -> GatewayResult<ModelUsage> {
    let (input_tokens, output_tokens) =
        usage.ok_or_else(|| ModelError::validation("completed stream omitted usage"))?;
    let status = match (input_tokens, output_tokens) {
        (Some(_), Some(_)) => UsageStatus::Complete,
        (None, None) => UsageStatus::Unknown,
        _ => UsageStatus::Partial,
    };
    if let (Some(price), Some(input), Some(output)) = (price, input_tokens, output_tokens) {
        let input_numerator = u128::from(input) * u128::from(price.input_micro_usd_per_million);
        let output_numerator = u128::from(output) * u128::from(price.output_micro_usd_per_million);
        let numerator = input_numerator
            .checked_add(output_numerator)
            .ok_or_else(|| ModelError::validation("model cost overflow"))?;
        let cost = numerator.div_ceil(1_000_000);
        let cost_micro_usd = u64::try_from(cost)
            .map_err(|_| ModelError::validation("model cost exceeds the accounting range"))?;
        Ok(ModelUsage {
            status,
            input_tokens,
            output_tokens,
            cost_micro_usd: Some(cost_micro_usd),
            currency: Some("USD".to_owned()),
            unknown_reason: None,
        })
    } else {
        let reason = if price.is_none() {
            "provider price profile is not configured"
        } else {
            "provider token usage is incomplete; cost cannot be calculated"
        };
        Ok(ModelUsage {
            status,
            input_tokens,
            output_tokens,
            cost_micro_usd: None,
            currency: price.map(|_| "USD".to_owned()),
            unknown_reason: Some(reason.to_owned()),
        })
    }
}

fn exact_fields(value: &Value, fields: &[&str]) -> GatewayResult<()> {
    let object = value
        .as_object()
        .ok_or_else(|| ModelError::validation("stream event data must be an object"))?;
    if object.len() != fields.len() || fields.iter().any(|field| !object.contains_key(*field)) {
        return Err(ModelError::validation(
            "stream event data has unexpected or missing fields",
        ));
    }
    Ok(())
}

fn required_string<'a>(value: &'a Value, field: &str) -> GatewayResult<&'a str> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ModelError::validation(format!("stream {field} must be a nonempty string")))
}

fn optional_u64(value: &Value) -> GatewayResult<Option<u64>> {
    if value.is_null() {
        return Ok(None);
    }
    value.as_u64().map(Some).ok_or_else(|| {
        ModelError::validation("usage token counts must be nonnegative integers or null")
    })
}
