use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{DomainError, DomainResult};

/// SHA-256 over the deterministic JSON representation shared by Sintera version 1.0 contracts.
/// Contract numbers are integers; schemas reject non-integer numbers before they reach this boundary.
pub fn canonical_hash<T: Serialize>(value: &T, hash_field: &str) -> DomainResult<String> {
    let mut value = serde_json::to_value(value)
        .map_err(|_| DomainError::validation("contract value cannot be converted to JSON"))?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| DomainError::validation("contract value must be a JSON object"))?;
    object
        .remove(hash_field)
        .ok_or_else(|| DomainError::validation("contract hash field is missing"))?;
    if contains_non_integer_number(&value) {
        return Err(DomainError::validation(
            "canonical contract numbers must be bounded integers",
        ));
    }
    let canonical = serde_json::to_vec(&value)
        .map_err(|_| DomainError::validation("contract value cannot be canonically serialized"))?;
    Ok(hex(&Sha256::digest(canonical)))
}

pub fn verify_canonical_hash<T: Serialize>(
    value: &T,
    actual: &str,
    field: &str,
) -> DomainResult<()> {
    require_lowercase_hex(actual, 64, field)?;
    if canonical_hash(value, field)? != actual {
        return Err(DomainError::validation(format!(
            "{field} does not match the canonical contract content"
        )));
    }
    Ok(())
}

pub fn require_lowercase_hex(value: &str, length: usize, field: &str) -> DomainResult<()> {
    if value.len() != length
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(DomainError::validation(format!(
            "{field} must contain exactly {length} lowercase hexadecimal characters"
        )));
    }
    Ok(())
}

pub fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    encoded
}

fn contains_non_integer_number(value: &Value) -> bool {
    match value {
        Value::Number(number) => number.as_i64().is_none() && number.as_u64().is_none(),
        Value::Array(values) => values.iter().any(contains_non_integer_number),
        Value::Object(values) => values.values().any(contains_non_integer_number),
        _ => false,
    }
}
