use serde_json::Value;

use crate::{ErrorCode, GatewayResult, ModelError};

const MAX_SCHEMA_DEPTH: usize = 32;
const MAX_SCHEMA_PROPERTIES: usize = 128;

/// Validate the deliberately small, strict JSON Schema subset supported by the first provider profile.
/// Unsupported keywords fail before provider spend instead of being silently ignored during validation.
pub fn preflight_schema(schema: &Value) -> GatewayResult<()> {
    validate_schema(schema, 0)
}

pub fn validate_instance(schema: &Value, instance: &Value) -> GatewayResult<()> {
    validate_value(schema, instance, 0)
}

fn validate_schema(schema: &Value, depth: usize) -> GatewayResult<()> {
    if depth > MAX_SCHEMA_DEPTH {
        return Err(unsupported("schema nesting exceeds the reviewed limit"));
    }
    let object = schema
        .as_object()
        .ok_or_else(|| unsupported("schema must be a JSON object"))?;
    if object.len() > MAX_SCHEMA_PROPERTIES {
        return Err(unsupported("schema exceeds its property budget"));
    }
    const SUPPORTED: &[&str] = &[
        "type",
        "properties",
        "required",
        "additionalProperties",
        "items",
        "enum",
        "const",
        "minLength",
        "maxLength",
        "minimum",
        "maximum",
        "minItems",
        "maxItems",
        "uniqueItems",
        "description",
        "title",
    ];
    if let Some(keyword) = object.keys().find(|key| !SUPPORTED.contains(&key.as_str())) {
        return Err(unsupported(format!(
            "schema keyword {keyword} is not supported by the strict provider profile"
        )));
    }
    let kind = object
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| unsupported("every strict schema node requires a string type"))?;
    if !matches!(
        kind,
        "object" | "array" | "string" | "integer" | "number" | "boolean" | "null"
    ) {
        return Err(unsupported("schema type is unknown"));
    }
    for keyword in ["minimum", "maximum"] {
        if object
            .get(keyword)
            .is_some_and(|value| value.as_i64().is_none() && value.as_u64().is_none())
        {
            return Err(unsupported("numeric schema bounds must be integers"));
        }
    }
    if let Some(enum_values) = object.get("enum") {
        let values = enum_values
            .as_array()
            .ok_or_else(|| unsupported("enum must be a nonempty array"))?;
        if values.is_empty() || values.iter().any(contains_non_integer_number) {
            return Err(unsupported("enum must contain supported JSON values"));
        }
    }
    if object.get("const").is_some_and(contains_non_integer_number) {
        return Err(unsupported("const contains a non-integer number"));
    }

    match kind {
        "object" => {
            if object.get("additionalProperties") != Some(&Value::Bool(false)) {
                return Err(unsupported(
                    "strict object schemas must set additionalProperties to false",
                ));
            }
            let properties = object
                .get("properties")
                .and_then(Value::as_object)
                .ok_or_else(|| unsupported("strict object schemas require properties"))?;
            if properties.len() > MAX_SCHEMA_PROPERTIES {
                return Err(unsupported("object schema exceeds its property limit"));
            }
            let required = object
                .get("required")
                .and_then(Value::as_array)
                .ok_or_else(|| unsupported("strict object schemas require a required array"))?;
            let mut required_names = Vec::with_capacity(required.len());
            for name in required {
                let name = name
                    .as_str()
                    .ok_or_else(|| unsupported("required entries must be strings"))?;
                if !properties.contains_key(name) {
                    return Err(unsupported(
                        "required names must identify declared properties",
                    ));
                }
                required_names.push(name);
            }
            required_names.sort_unstable();
            required_names.dedup();
            if required_names.len() != properties.len() || required.len() != properties.len() {
                return Err(unsupported(
                    "strict object schemas must require every declared property exactly once",
                ));
            }
            for property in properties.values() {
                validate_schema(property, depth + 1)?;
            }
        }
        "array" => {
            let items = object
                .get("items")
                .ok_or_else(|| unsupported("array schemas require items"))?;
            validate_schema(items, depth + 1)?;
        }
        _ => {
            if object.contains_key("properties")
                || object.contains_key("required")
                || object.contains_key("additionalProperties")
                || object.contains_key("items")
            {
                return Err(unsupported(
                    "schema keyword does not match its declared type",
                ));
            }
        }
    }
    Ok(())
}

fn contains_non_integer_number(value: &Value) -> bool {
    match value {
        Value::Number(number) => number.as_i64().is_none() && number.as_u64().is_none(),
        Value::Array(values) => values.iter().any(contains_non_integer_number),
        Value::Object(values) => values.values().any(contains_non_integer_number),
        _ => false,
    }
}

fn unsupported(message: impl Into<String>) -> ModelError {
    ModelError::new(ErrorCode::CapabilityUnsupported, message)
}

fn invalid(message: impl Into<String>) -> ModelError {
    ModelError::new(ErrorCode::ContractValidationFailed, message)
}

fn validate_value(schema: &Value, instance: &Value, depth: usize) -> GatewayResult<()> {
    if depth > MAX_SCHEMA_DEPTH {
        return Err(invalid(
            "structured value exceeds the reviewed nesting limit",
        ));
    }
    let schema = schema
        .as_object()
        .ok_or_else(|| invalid("schema is not an object"))?;
    let kind = schema
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("schema type is missing"))?;
    let matches_type = match kind {
        "object" => instance.is_object(),
        "array" => instance.is_array(),
        "string" => instance.is_string(),
        "integer" => instance
            .as_number()
            .is_some_and(|number| number.as_i64().is_some() || number.as_u64().is_some()),
        "number" => instance.is_number(),
        "boolean" => instance.is_boolean(),
        "null" => instance.is_null(),
        _ => false,
    };
    if !matches_type {
        return Err(invalid(
            "structured value does not match the declared schema type",
        ));
    }
    if let Some(expected) = schema.get("const")
        && instance != expected
    {
        return Err(invalid("structured value does not match const"));
    }
    if let Some(expected) = schema.get("enum").and_then(Value::as_array)
        && !expected.contains(instance)
    {
        return Err(invalid("structured value is not in the declared enum"));
    }
    match instance {
        Value::Object(values) => {
            let properties = schema
                .get("properties")
                .and_then(Value::as_object)
                .ok_or_else(|| invalid("object schema properties are missing"))?;
            if values.keys().any(|name| !properties.contains_key(name)) {
                return Err(invalid("structured object contains an undeclared property"));
            }
            let required = schema
                .get("required")
                .and_then(Value::as_array)
                .ok_or_else(|| invalid("object schema required list is missing"))?;
            for name in required {
                let name = name
                    .as_str()
                    .ok_or_else(|| invalid("required entry is not a string"))?;
                if !values.contains_key(name) {
                    return Err(invalid("structured object is missing a required property"));
                }
            }
            for (name, value) in values {
                validate_value(&properties[name], value, depth + 1)?;
            }
        }
        Value::Array(values) => {
            if schema
                .get("minItems")
                .and_then(Value::as_u64)
                .is_some_and(|minimum| values.len() < minimum as usize)
                || schema
                    .get("maxItems")
                    .and_then(Value::as_u64)
                    .is_some_and(|maximum| values.len() > maximum as usize)
            {
                return Err(invalid("structured array violates its item bounds"));
            }
            if schema.get("uniqueItems") == Some(&Value::Bool(true))
                && values
                    .iter()
                    .enumerate()
                    .any(|(index, value)| values[..index].contains(value))
            {
                return Err(invalid("structured array items must be unique"));
            }
            let items = schema
                .get("items")
                .ok_or_else(|| invalid("array schema items are missing"))?;
            for value in values {
                validate_value(items, value, depth + 1)?;
            }
        }
        Value::String(value) => {
            let length = value.chars().count() as u64;
            if schema
                .get("minLength")
                .and_then(Value::as_u64)
                .is_some_and(|minimum| length < minimum)
                || schema
                    .get("maxLength")
                    .and_then(Value::as_u64)
                    .is_some_and(|maximum| length > maximum)
            {
                return Err(invalid("structured string violates its length bounds"));
            }
        }
        Value::Number(number) => {
            let value = number
                .as_i64()
                .or_else(|| number.as_u64().and_then(|value| i64::try_from(value).ok()))
                .ok_or_else(|| invalid("numeric value exceeds the reviewed integer range"))?;
            if schema
                .get("minimum")
                .and_then(Value::as_i64)
                .is_some_and(|minimum| value < minimum)
                || schema
                    .get("maximum")
                    .and_then(Value::as_i64)
                    .is_some_and(|maximum| value > maximum)
            {
                return Err(invalid("numeric value violates its bounds"));
            }
        }
        _ => {}
    }
    Ok(())
}
