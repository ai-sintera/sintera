use serde_json::{Map, Value, json};
use sintera_domain::{DomainError, DomainResult, require_lowercase_hex};

use crate::{SideEffect, TOOL_CONTRACT_VERSION, ToolSchema};

#[derive(Debug, Clone)]
pub struct NativeToolRegistry {
    schemas: Vec<ToolSchema>,
}

impl NativeToolRegistry {
    pub fn new() -> DomainResult<Self> {
        let mut schemas = vec![
            schema(
                "list",
                "List bounded regular files and directories without following links.",
                json!({
                    "type": "object", "additionalProperties": false,
                    "required": ["path", "max_entries"],
                    "properties": {
                        "path": bounded_string(1, 512),
                        "max_entries": {"type": "integer", "minimum": 1, "maximum": 1024}
                    }
                }),
                SideEffect::ReadOnlyIdempotent,
                false,
            ),
            schema(
                "read",
                "Read one bounded UTF-8 regular file inside the assigned worktree.",
                json!({
                    "type": "object", "additionalProperties": false,
                    "required": ["path"],
                    "properties": {"path": bounded_string(1, 512)}
                }),
                SideEffect::ReadOnlyIdempotent,
                false,
            ),
            schema(
                "search",
                "Search UTF-8 regular files for a literal bounded substring without following links.",
                json!({
                    "type": "object", "additionalProperties": false,
                    "required": ["path", "pattern", "max_results"],
                    "properties": {
                        "path": bounded_string(1, 512),
                        "pattern": bounded_string(1, 1024),
                        "max_results": {"type": "integer", "minimum": 1, "maximum": 1024}
                    }
                }),
                SideEffect::ReadOnlyIdempotent,
                false,
            ),
            schema(
                "write",
                "Create or replace one regular file inside an approved write root.",
                json!({
                    "type": "object", "additionalProperties": false,
                    "required": ["path", "content"],
                    "properties": {"path": bounded_string(1, 512), "content": bounded_string(0, 1_048_576)}
                }),
                SideEffect::WorkspaceMutation,
                true,
            ),
            schema(
                "patch",
                "Replace exactly one literal string occurrence in one regular worktree file.",
                json!({
                    "type": "object", "additionalProperties": false,
                    "required": ["path", "old_string", "new_string"],
                    "properties": {
                        "path": bounded_string(1, 512),
                        "old_string": bounded_string(1, 1_048_576),
                        "new_string": bounded_string(0, 1_048_576)
                    }
                }),
                SideEffect::WorkspaceMutation,
                true,
            ),
            schema(
                "git_inspect",
                "Run a fixed read-only Git status, HEAD, or bounded log inspection.",
                json!({
                    "type": "object", "additionalProperties": false,
                    "required": ["operation", "max_entries"],
                    "properties": {
                        "operation": {"type": "string", "enum": ["status", "head", "log"]},
                        "max_entries": {"type": "integer", "minimum": 1, "maximum": 256}
                    }
                }),
                SideEffect::ReadOnlyIdempotent,
                false,
            ),
            schema(
                "git_diff",
                "Diff the assigned worktree against its admitted base with external diff drivers disabled.",
                json!({
                    "type": "object", "additionalProperties": false,
                    "required": ["base_revision", "path"],
                    "properties": {"base_revision": bounded_string(40, 40), "path": bounded_string(1, 512)}
                }),
                SideEffect::ReadOnlyIdempotent,
                false,
            ),
            schema(
                "command",
                "Run one operator-approved fixed executable and fixed argv; no shell or dynamic argv.",
                json!({
                    "type": "object", "additionalProperties": false,
                    "required": ["id", "arguments"],
                    "properties": {
                        "id": bounded_string(1, 128),
                        "arguments": {"type": "object", "additionalProperties": false, "properties": {}, "required": []}
                    }
                }),
                SideEffect::ExternalMutation,
                true,
            ),
        ];
        for schema in &mut schemas {
            schema.output_schema = json!({"type": "object"});
            *schema = schema.clone().seal()?;
        }
        schemas.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(Self { schemas })
    }

    pub fn schemas(&self) -> &[ToolSchema] {
        &self.schemas
    }

    pub fn get(&self, name: &str, version: &str) -> DomainResult<&ToolSchema> {
        if version != TOOL_CONTRACT_VERSION {
            return Err(DomainError::new(
                sintera_domain::ErrorCode::SchemaVersionUnsupported,
                "unknown tool contract major",
            ));
        }
        self.schemas
            .iter()
            .find(|schema| schema.name == name)
            .ok_or_else(|| DomainError::validation("unknown native tool"))
    }

    pub fn validate_arguments(&self, name: &str, arguments: &Value) -> Result<(), &'static str> {
        let object = arguments.as_object().ok_or("invalid_arguments")?;
        match name {
            "list" => {
                exact_keys(object, &["path", "max_entries"])?;
                string_argument(object, "path", 1, 512)?;
                integer_argument(object, "max_entries", 1, 1024)?;
            }
            "read" => {
                exact_keys(object, &["path"])?;
                string_argument(object, "path", 1, 512)?;
            }
            "search" => {
                exact_keys(object, &["path", "pattern", "max_results"])?;
                string_argument(object, "path", 1, 512)?;
                string_argument(object, "pattern", 1, 1024)?;
                integer_argument(object, "max_results", 1, 1024)?;
            }
            "write" => {
                exact_keys(object, &["path", "content"])?;
                string_argument(object, "path", 1, 512)?;
                string_argument(object, "content", 0, 1_048_576)?;
            }
            "patch" => {
                exact_keys(object, &["path", "old_string", "new_string"])?;
                string_argument(object, "path", 1, 512)?;
                string_argument(object, "old_string", 1, 1_048_576)?;
                string_argument(object, "new_string", 0, 1_048_576)?;
            }
            "git_inspect" => {
                exact_keys(object, &["operation", "max_entries"])?;
                let operation = string_argument(object, "operation", 1, 16)?;
                if !matches!(operation, "status" | "head" | "log") {
                    return Err("invalid_arguments");
                }
                integer_argument(object, "max_entries", 1, 256)?;
            }
            "git_diff" => {
                exact_keys(object, &["base_revision", "path"])?;
                let revision = string_argument(object, "base_revision", 40, 40)?;
                require_lowercase_hex(revision, 40, "base_revision")
                    .map_err(|_| "invalid_arguments")?;
                string_argument(object, "path", 1, 512)?;
            }
            "command" => {
                exact_keys(object, &["id", "arguments"])?;
                string_argument(object, "id", 1, 128)?;
                if !object["arguments"]
                    .as_object()
                    .is_some_and(|arguments| arguments.is_empty())
                {
                    return Err("invalid_arguments");
                }
            }
            _ => return Err("unknown_tool"),
        }
        Ok(())
    }
}

fn schema(
    name: &str,
    description: &str,
    input_schema: Value,
    side_effect: SideEffect,
    approval_required: bool,
) -> ToolSchema {
    ToolSchema {
        schema_version: TOOL_CONTRACT_VERSION.into(),
        name: name.into(),
        contract_version: TOOL_CONTRACT_VERSION.into(),
        description: description.into(),
        input_schema,
        output_schema: json!({"type": "object"}),
        side_effect,
        approval_required,
        timeout_seconds: if name == "command" { 120 } else { 30 },
        max_output_bytes: 65_536,
        content_hash: String::new(),
    }
}

fn bounded_string(minimum: usize, maximum: usize) -> Value {
    json!({"type": "string", "minLength": minimum, "maxLength": maximum})
}

fn exact_keys(object: &Map<String, Value>, keys: &[&str]) -> Result<(), &'static str> {
    if object.len() != keys.len() || keys.iter().any(|key| !object.contains_key(*key)) {
        return Err("invalid_arguments");
    }
    Ok(())
}

fn string_argument<'a>(
    object: &'a Map<String, Value>,
    name: &str,
    minimum: usize,
    maximum: usize,
) -> Result<&'a str, &'static str> {
    let value = object
        .get(name)
        .and_then(Value::as_str)
        .ok_or("invalid_arguments")?;
    let length = value.chars().count();
    if length < minimum || length > maximum {
        return Err("invalid_arguments");
    }
    Ok(value)
}

fn integer_argument(
    object: &Map<String, Value>,
    name: &str,
    minimum: u64,
    maximum: u64,
) -> Result<u64, &'static str> {
    let value = object
        .get(name)
        .and_then(Value::as_u64)
        .ok_or("invalid_arguments")?;
    if value < minimum || value > maximum {
        return Err("invalid_arguments");
    }
    Ok(value)
}
