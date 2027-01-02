use std::collections::BTreeSet;
use std::path::Path;

use sintera_evaluator::TrustedEvaluatorPack;
use sintera_model_gateway::RunConfiguration;

use crate::ApiError;

/// Resolve exact pack references from operator configuration outside the candidate repository.
/// This admission step performs no provider construction, credential resolution, or network call.
pub fn compose_real_evaluator_packs(
    configuration_path: impl AsRef<Path>,
    repository: impl AsRef<Path>,
    configuration: &RunConfiguration,
) -> Result<Vec<TrustedEvaluatorPack>, ApiError> {
    configuration.validate().map_err(ApiError::from_model)?;
    let configuration_path = configuration_path
        .as_ref()
        .canonicalize()
        .map_err(|_| ApiError {
            code: sintera_domain::ErrorCode::NotFound,
            message: "provider_not_configured: run configuration cannot be canonicalized".into(),
        })?;
    let configuration_root = configuration_path.parent().ok_or_else(|| ApiError {
        code: sintera_domain::ErrorCode::PolicyDenied,
        message: "policy_denied: run configuration has no trusted parent".into(),
    })?;
    let pack_root = configuration_root.join("evaluator-packs");
    if fs_metadata(&pack_root)?.file_type().is_symlink() {
        return Err(ApiError {
            code: sintera_domain::ErrorCode::PolicyDenied,
            message: "policy_denied: evaluator pack root must not be a symlink".into(),
        });
    }
    let pack_root = pack_root.canonicalize().map_err(|_| ApiError {
        code: sintera_domain::ErrorCode::NotFound,
        message: "provider_not_configured: trusted evaluator-packs directory is unavailable".into(),
    })?;
    if !pack_root.is_dir() {
        return Err(ApiError {
            code: sintera_domain::ErrorCode::PolicyDenied,
            message: "policy_denied: evaluator pack root must be a directory".into(),
        });
    }
    let repository = repository.as_ref().canonicalize().map_err(|_| ApiError {
        code: sintera_domain::ErrorCode::NotFound,
        message: "execution repository cannot be canonicalized".into(),
    })?;
    if pack_root.starts_with(&repository) {
        return Err(ApiError {
            code: sintera_domain::ErrorCode::PolicyDenied,
            message: "policy_denied: candidate-controlled evaluator packs are forbidden".into(),
        });
    }
    if configuration.evaluator_packs.is_empty() || configuration.evaluator_packs.len() > 16 {
        return Err(ApiError {
            code: sintera_domain::ErrorCode::ContractValidationFailed,
            message: "real composition requires between one and sixteen evaluator packs".into(),
        });
    }
    let mut selected_identities = BTreeSet::new();
    let mut selected = Vec::new();
    for reference in &configuration.evaluator_packs {
        if !valid_component(&reference.id, false) || !valid_component(&reference.version, true) {
            return Err(ApiError {
                code: sintera_domain::ErrorCode::ContractValidationFailed,
                message: "evaluator pack reference cannot form a safe trusted filename".into(),
            });
        }
        if !selected_identities.insert((reference.id.clone(), reference.version.clone())) {
            return Err(ApiError {
                code: sintera_domain::ErrorCode::ContractValidationFailed,
                message: "duplicate evaluator pack references are forbidden".into(),
            });
        }
        let path = pack_root.join(format!("{}-{}.json", reference.id, reference.version));
        let pack = TrustedEvaluatorPack::load(path)?;
        if pack.id != reference.id
            || pack.version != reference.version
            || pack.content_hash != reference.content_hash
        {
            return Err(ApiError {
                code: sintera_domain::ErrorCode::ContractValidationFailed,
                message: "selected evaluator pack does not match its admitted reference".into(),
            });
        }
        selected.push(pack);
    }
    Ok(selected)
}

fn fs_metadata(path: &Path) -> Result<std::fs::Metadata, ApiError> {
    std::fs::symlink_metadata(path).map_err(|_| ApiError {
        code: sintera_domain::ErrorCode::NotFound,
        message: "provider_not_configured: trusted evaluator-packs directory is unavailable".into(),
    })
}

fn valid_component(value: &str, numeric_version: bool) -> bool {
    let mut bytes = value.bytes();
    let valid_first = bytes.next().is_some_and(|byte| {
        if numeric_version {
            byte.is_ascii_digit()
        } else {
            byte.is_ascii_lowercase() || byte.is_ascii_digit()
        }
    });
    valid_first
        && value.len() <= 128
        && bytes.all(|byte| {
            if numeric_version {
                byte.is_ascii_digit() || byte == b'.'
            } else {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
            }
        })
        && if numeric_version {
            value.split('.').count() == 3
                && value
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        } else {
            true
        }
}
