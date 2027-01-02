use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use serde_json::Value;
use sintera_domain::OffsetDateTime;
use sintera_model_gateway::{
    ErrorCode, GatewayResult, ModelError, ModelEvent, ModelEventType, ModelRequest, ProviderError,
};

const MAX_WIRE_BYTES: usize = 2 * 1024 * 1024;
const MAX_WIRE_EVENT_BYTES: usize = 256 * 1024;

#[derive(Debug, Default)]
struct TextState {
    delta: String,
    done: Option<String>,
}

#[derive(Debug)]
struct ToolState {
    call_id: String,
    name: String,
    arguments: String,
    done: bool,
}

pub(crate) fn parse_sse(
    mut reader: Box<dyn Read>,
    request: &ModelRequest,
    credential: &str,
    sink: &mut dyn FnMut(ModelEvent) -> GatewayResult<()>,
) -> Result<(), ProviderError> {
    let mut parser = Parser {
        request,
        credential,
        sink,
        sequence: 1,
        response_id: None,
        model: None,
        text: BTreeMap::new(),
        tools: BTreeMap::new(),
        terminal: false,
        refused: false,
        event_name: String::new(),
        event_data: Vec::new(),
    };
    let mut pending = Vec::with_capacity(8192);
    let mut buffer = [0_u8; 8192];
    let mut total = 0_usize;
    loop {
        let read = reader.read(&mut buffer).map_err(|error| {
            ProviderError::ambiguous(ModelError::new(
                if error.kind() == std::io::ErrorKind::TimedOut {
                    ErrorCode::Timeout
                } else {
                    ErrorCode::ExecutionFailed
                },
                "provider response stream could not be read",
            ))
        })?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read);
        if total > MAX_WIRE_BYTES {
            return Err(output_limit());
        }
        pending.extend_from_slice(&buffer[..read]);
        while let Some(newline) = pending.iter().position(|byte| *byte == b'\n') {
            let mut line = pending.drain(..=newline).collect::<Vec<_>>();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let line = String::from_utf8(line).map_err(|_| invalid("SSE line is not UTF-8"))?;
            parser.process_line(&line)?;
        }
        if pending.len() > MAX_WIRE_EVENT_BYTES {
            return Err(output_limit());
        }
    }
    if !pending.is_empty() {
        let line = String::from_utf8(pending).map_err(|_| invalid("SSE line is not UTF-8"))?;
        parser.process_line(&line)?;
    }
    parser.dispatch()?;
    if !parser.terminal {
        return Err(invalid("provider stream ended before a terminal response"));
    }
    Ok(())
}

struct Parser<'a> {
    request: &'a ModelRequest,
    credential: &'a str,
    sink: &'a mut dyn FnMut(ModelEvent) -> GatewayResult<()>,
    sequence: u64,
    response_id: Option<String>,
    model: Option<String>,
    text: BTreeMap<String, TextState>,
    tools: BTreeMap<String, ToolState>,
    terminal: bool,
    refused: bool,
    event_name: String,
    event_data: Vec<String>,
}

impl Parser<'_> {
    fn process_line(&mut self, line: &str) -> Result<(), ProviderError> {
        if line.is_empty() {
            return self.dispatch();
        }
        if line.starts_with(':') {
            return Ok(());
        }
        let (field, value) = line
            .split_once(':')
            .map(|(field, value)| (field, value.strip_prefix(' ').unwrap_or(value)))
            .unwrap_or((line, ""));
        match field {
            "event" => {
                if !self.event_name.is_empty() {
                    return Err(invalid("SSE event contains multiple event fields"));
                }
                self.event_name = value.to_owned();
            }
            "data" => {
                self.event_data.push(value.to_owned());
                if self.event_data.iter().map(String::len).sum::<usize>() > MAX_WIRE_EVENT_BYTES {
                    return Err(output_limit());
                }
            }
            "id" | "retry" => {
                return Err(invalid(
                    "SSE reconnect fields are outside the provider profile",
                ));
            }
            _ => return Err(invalid("SSE field is not supported")),
        }
        Ok(())
    }

    fn dispatch(&mut self) -> Result<(), ProviderError> {
        if self.event_name.is_empty() && self.event_data.is_empty() {
            return Ok(());
        }
        if self.event_name.is_empty() || self.event_data.is_empty() {
            return Err(invalid("SSE event is missing its event name or data"));
        }
        if self.terminal {
            return Err(invalid(
                "provider sent an event after the terminal response",
            ));
        }
        let name = std::mem::take(&mut self.event_name);
        let data = std::mem::take(&mut self.event_data).join("\n");
        if data.len() > MAX_WIRE_EVENT_BYTES {
            return Err(output_limit());
        }
        let value: Value =
            serde_json::from_str(&data).map_err(|_| invalid("SSE data is not JSON"))?;
        if value
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|event_type| event_type != name)
        {
            return Err(invalid("SSE event name and payload type disagree"));
        }
        self.handle(&name, &value)
    }

    fn handle(&mut self, name: &str, value: &Value) -> Result<(), ProviderError> {
        match name {
            "response.created" => {
                let response = response_object(value)?;
                let id = required_string(response, "id")?;
                let model = required_string(response, "model")?;
                if self.response_id.is_some() {
                    return Err(invalid("response.created was repeated"));
                }
                if model != self.request.model {
                    return Err(invalid("provider changed the pinned model"));
                }
                self.response_id = Some(id.to_owned());
                self.model = Some(model.to_owned());
                self.emit(
                    ModelEventType::Created,
                    serde_json::json!({"response_id": id, "model": model}),
                )?;
            }
            "response.output_text.delta" => {
                self.require_created()?;
                let item_id = required_string(value, "item_id")?;
                let delta = required_string(value, "delta")?;
                if delta.is_empty() {
                    return Ok(());
                }
                let state = self.text.entry(item_id.to_owned()).or_default();
                if state.delta.len().saturating_add(delta.len()) > 262_144 {
                    return Err(output_limit());
                }
                state.delta.push_str(delta);
                self.emit(
                    ModelEventType::TextDelta,
                    serde_json::json!({"item_id": item_id, "delta": delta}),
                )?;
            }
            "response.output_text.done" => {
                self.require_created()?;
                let item_id = required_string(value, "item_id")?;
                let text = required_string_allow_empty(value, "text")?;
                let state = self.text.entry(item_id.to_owned()).or_default();
                if !state.delta.is_empty() && state.delta != text {
                    return Err(invalid(
                        "response.output_text.done does not match its deltas",
                    ));
                }
                state.done = Some(text.to_owned());
            }
            "response.output_item.added" => {
                self.require_created()?;
                let item = value
                    .get("item")
                    .and_then(Value::as_object)
                    .ok_or_else(|| invalid("output_item.added has no item"))?;
                match required_string(item, "type")? {
                    "function_call" => {
                        let item_id = required_string(item, "id")?;
                        let call_id = required_string(item, "call_id")?;
                        let function = required_string(item, "name")?;
                        if self.tools.contains_key(item_id)
                            || self.tools.values().any(|tool| tool.call_id == call_id)
                        {
                            return Err(invalid("function call identity was repeated"));
                        }
                        self.tools.insert(
                            item_id.to_owned(),
                            ToolState {
                                call_id: call_id.to_owned(),
                                name: function.to_owned(),
                                arguments: String::new(),
                                done: false,
                            },
                        );
                    }
                    "message" => {}
                    "refusal" => self.refused = true,
                    _ => return Err(invalid("provider returned an unsupported output item")),
                }
            }
            "response.function_call_arguments.delta" => {
                self.require_created()?;
                let item_id = required_string(value, "item_id")?;
                let delta = required_string_allow_empty(value, "delta")?;
                let (call_id, function) = {
                    let state = self
                        .tools
                        .get_mut(item_id)
                        .ok_or_else(|| invalid("function argument delta has no output item"))?;
                    if state.done {
                        return Err(invalid("function argument delta follows completion"));
                    }
                    if state.arguments.len().saturating_add(delta.len()) > 262_144 {
                        return Err(output_limit());
                    }
                    state.arguments.push_str(delta);
                    (state.call_id.clone(), state.name.clone())
                };
                if !delta.is_empty() {
                    self.emit(
                        ModelEventType::ToolCallDelta,
                        serde_json::json!({"call_id": call_id, "name": function, "delta": delta}),
                    )?;
                }
            }
            "response.function_call_arguments.done" => {
                self.require_created()?;
                let item_id = required_string(value, "item_id")?;
                let arguments = required_string_allow_empty(value, "arguments")?;
                let (call_id, function, emit_arguments) = {
                    let state = self.tools.get_mut(item_id).ok_or_else(|| {
                        invalid("function argument completion has no output item")
                    })?;
                    if state.done {
                        return Err(invalid("function arguments completed more than once"));
                    }
                    if !state.arguments.is_empty() && state.arguments != arguments {
                        return Err(invalid("function arguments.done does not match its deltas"));
                    }
                    let emit_arguments = state.arguments.is_empty() && !arguments.is_empty();
                    state.arguments = arguments.to_owned();
                    state.done = true;
                    (state.call_id.clone(), state.name.clone(), emit_arguments)
                };
                if emit_arguments {
                    self.emit(
                        ModelEventType::ToolCallDelta,
                        serde_json::json!({"call_id": call_id, "name": function, "delta": arguments}),
                    )?;
                }
                self.emit(
                    ModelEventType::ToolCallDone,
                    serde_json::json!({"call_id": call_id}),
                )?;
            }
            "response.output_item.done" => {
                self.require_created()?;
                if let Some(item) = value.get("item").and_then(Value::as_object)
                    && item.get("type").and_then(Value::as_str) == Some("function_call")
                {
                    self.validate_final_tool(item)?;
                }
            }
            "response.refusal.delta" | "response.refusal.done" => {
                self.require_created()?;
                self.refused = true;
            }
            "response.completed" => self.complete(value)?,
            "response.failed" | "response.incomplete" => {
                self.require_created()?;
                self.terminal = true;
                let incomplete = name == "response.incomplete";
                self.emit(
                    if incomplete {
                        ModelEventType::Incomplete
                    } else {
                        ModelEventType::Failed
                    },
                    serde_json::json!({"reason": "provider returned a non-completed response"}),
                )?;
                return Err(ProviderError::ambiguous(ModelError::new(
                    if incomplete {
                        ErrorCode::ContractValidationFailed
                    } else {
                        ErrorCode::ExecutionFailed
                    },
                    "provider response did not complete successfully",
                )));
            }
            "error" => {
                self.require_created()?;
                self.terminal = true;
                self.emit(
                    ModelEventType::Error,
                    serde_json::json!({"reason": "provider returned a streaming error"}),
                )?;
                return Err(ProviderError::ambiguous(ModelError::new(
                    ErrorCode::ExecutionFailed,
                    "provider returned a streaming error",
                )));
            }
            "response.queued"
            | "response.in_progress"
            | "response.content_part.added"
            | "response.content_part.done" => self.require_created()?,
            _ => return Err(invalid("provider returned an unknown Responses event type")),
        }
        Ok(())
    }

    fn complete(&mut self, value: &Value) -> Result<(), ProviderError> {
        self.require_created()?;
        let response = response_object(value)?;
        if required_string(response, "id")? != self.response_id.as_deref().unwrap_or_default()
            || required_string(response, "model")? != self.model.as_deref().unwrap_or_default()
        {
            return Err(invalid(
                "terminal response identity differs from response.created",
            ));
        }
        if response.get("status").and_then(Value::as_str) != Some("completed") {
            return Err(invalid("response.completed has a non-completed status"));
        }
        let output = response
            .get("output")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("completed response has no output array"))?;
        let mut final_text = BTreeSet::new();
        let mut final_tools = BTreeSet::new();
        for item in output {
            let item = item
                .as_object()
                .ok_or_else(|| invalid("response output item is not an object"))?;
            match required_string(item, "type")? {
                "message" => {
                    let item_id = required_string(item, "id")?;
                    final_text.insert(item_id.to_owned());
                    let content = item
                        .get("content")
                        .and_then(Value::as_array)
                        .ok_or_else(|| invalid("message output has no content array"))?;
                    let mut text = String::new();
                    for part in content {
                        let part = part
                            .as_object()
                            .ok_or_else(|| invalid("message content part is not an object"))?;
                        match required_string(part, "type")? {
                            "output_text" => {
                                text.push_str(required_string_allow_empty(part, "text")?)
                            }
                            "refusal" => self.refused = true,
                            _ => return Err(invalid("message content type is unsupported")),
                        }
                    }
                    let emit_final = {
                        let state = self.text.entry(item_id.to_owned()).or_default();
                        if !state.delta.is_empty() && state.delta != text {
                            return Err(invalid("terminal message text differs from its deltas"));
                        }
                        if let Some(done) = &state.done
                            && done != &text
                        {
                            return Err(invalid(
                                "terminal message text differs from output_text.done",
                            ));
                        }
                        state.delta.is_empty() && !text.is_empty()
                    };
                    if emit_final {
                        self.text.get_mut(item_id).expect("inserted").delta = text.clone();
                        self.emit(
                            ModelEventType::TextDelta,
                            serde_json::json!({"item_id": item_id, "delta": text}),
                        )?;
                    }
                }
                "function_call" => {
                    let item_id = required_string(item, "id")?;
                    final_tools.insert(item_id.to_owned());
                    self.validate_final_tool(item)?;
                    if !self.tools.get(item_id).is_some_and(|tool| tool.done) {
                        return Err(invalid(
                            "terminal function call never completed its arguments",
                        ));
                    }
                }
                "refusal" => self.refused = true,
                _ => return Err(invalid("terminal output contains an unsupported item")),
            }
        }
        if self.text.keys().any(|id| !final_text.contains(id))
            || self.tools.keys().any(|id| !final_tools.contains(id))
        {
            return Err(invalid(
                "terminal output omits a streamed message or function call",
            ));
        }
        if self.contains_reflected_credential(response) {
            return Err(ProviderError::ambiguous(ModelError::new(
                ErrorCode::CredentialBoundaryViolation,
                "provider output contained the credential canary; terminal output was withheld",
            )));
        }
        let usage = response
            .get("usage")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({"input_tokens": null, "output_tokens": null}));
        let input_tokens = optional_usage(&usage, "input_tokens")?;
        let output_tokens = optional_usage(&usage, "output_tokens")?;
        self.terminal = true;
        if self.refused {
            self.emit(
                ModelEventType::Refused,
                serde_json::json!({"reason": "provider refused the request"}),
            )?;
        } else {
            self.emit(
                ModelEventType::Completed,
                serde_json::json!({
                    "response_id": self.response_id.as_deref().unwrap_or_default(),
                    "model": self.model.as_deref().unwrap_or_default(),
                    "usage": {"input_tokens": input_tokens, "output_tokens": output_tokens}
                }),
            )?;
        }
        Ok(())
    }

    fn validate_final_tool(
        &self,
        item: &serde_json::Map<String, Value>,
    ) -> Result<(), ProviderError> {
        let item_id = required_string(item, "id")?;
        let tool = self
            .tools
            .get(item_id)
            .ok_or_else(|| invalid("terminal function call has no streamed output item"))?;
        if required_string(item, "call_id")? != tool.call_id
            || required_string(item, "name")? != tool.name
            || required_string_allow_empty(item, "arguments")? != tool.arguments
        {
            return Err(invalid(
                "terminal function call differs from its streamed identity or arguments",
            ));
        }
        Ok(())
    }

    fn contains_reflected_credential(&self, response: &serde_json::Map<String, Value>) -> bool {
        if self.credential.is_empty() {
            return false;
        }
        Value::Object(response.clone())
            .to_string()
            .contains(self.credential)
            || self
                .text
                .values()
                .any(|state| state.delta.contains(self.credential))
            || self
                .tools
                .values()
                .any(|tool| tool.arguments.contains(self.credential))
    }

    fn require_created(&self) -> Result<(), ProviderError> {
        if self.response_id.is_none() {
            return Err(invalid("Responses event arrived before response.created"));
        }
        Ok(())
    }

    fn emit(&mut self, event_type: ModelEventType, data: Value) -> Result<(), ProviderError> {
        let event = ModelEvent {
            schema_version: "1.0".to_owned(),
            request_id: self.request.request_id.clone(),
            sequence: self.sequence,
            event_type,
            data,
            occurred_at: OffsetDateTime::now_utc(),
        };
        self.sequence += 1;
        (self.sink)(event).map_err(ProviderError::ambiguous)
    }
}

fn response_object(value: &Value) -> Result<&serde_json::Map<String, Value>, ProviderError> {
    value
        .get("response")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("Responses event has no response object"))
}

trait ObjectFields {
    fn field(&self, field: &str) -> Option<&Value>;
}

impl ObjectFields for Value {
    fn field(&self, field: &str) -> Option<&Value> {
        self.get(field)
    }
}

impl ObjectFields for serde_json::Map<String, Value> {
    fn field(&self, field: &str) -> Option<&Value> {
        self.get(field)
    }
}

fn required_string<'a, O: ObjectFields + ?Sized>(
    value: &'a O,
    field: &str,
) -> Result<&'a str, ProviderError> {
    required_string_allow_empty(value, field).and_then(|value| {
        if value.is_empty() {
            Err(invalid(format!("Responses field {field} is empty")))
        } else {
            Ok(value)
        }
    })
}

fn required_string_allow_empty<'a, O: ObjectFields + ?Sized>(
    value: &'a O,
    field: &str,
) -> Result<&'a str, ProviderError> {
    value.field(field).and_then(Value::as_str).ok_or_else(|| {
        invalid(format!(
            "Responses field {field} is missing or not a string"
        ))
    })
}

fn optional_usage(value: &Value, field: &str) -> Result<Option<u64>, ProviderError> {
    let Some(value) = value.get(field) else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    value
        .as_u64()
        .map(Some)
        .ok_or_else(|| invalid("provider usage is not a nonnegative integer or null"))
}

fn invalid(message: impl Into<String>) -> ProviderError {
    ProviderError::ambiguous(ModelError::new(
        ErrorCode::ContractValidationFailed,
        message,
    ))
}

fn output_limit() -> ProviderError {
    ProviderError::ambiguous(ModelError::new(
        ErrorCode::OutputLimitExceeded,
        "provider response exceeded its bounded stream size",
    ))
}
