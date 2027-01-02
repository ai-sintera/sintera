use sintera_domain::OffsetDateTime;

use crate::{
    DisclosureGrant, ErrorCode, ExecutionPolicy, GatewayResult, InputSourceKind, ModelError,
    ModelRequest,
};

/// Enforce the same outbound-content policy at both gateway and concrete adapter boundaries.
/// This is intentionally available to reviewed provider adapters, not a caller-selectable override.
pub fn enforce_disclosure(
    request: &ModelRequest,
    grant: &DisclosureGrant,
    policy: &ExecutionPolicy,
) -> GatewayResult<()> {
    if grant.is_expired(OffsetDateTime::now_utc()) {
        return Err(ModelError::new(
            ErrorCode::DisclosureDenied,
            "disclosure grant expired before provider execution",
        ));
    }
    for input in &request.input {
        authorize_input(input, grant, policy)?;
    }
    Ok(())
}

fn authorize_input(
    input: &crate::ModelInput,
    grant: &DisclosureGrant,
    policy: &ExecutionPolicy,
) -> GatewayResult<()> {
    let category = match input.source.kind {
        InputSourceKind::OperatorInstruction => None,
        // Provider-originated assistant content is untrusted data, not an operator instruction. Returning
        // it to the same fixed origin discloses no new local source and grants no execution authority.
        InputSourceKind::ModelOutput => None,
        InputSourceKind::Brief if grant.brief_allowed => None,
        InputSourceKind::Brief => {
            return Err(ModelError::new(
                ErrorCode::DisclosureDenied,
                "the disclosure grant does not authorize the brief",
            ));
        }
        InputSourceKind::Repository => {
            let path = input.source.path.as_deref().ok_or_else(|| {
                ModelError::new(ErrorCode::DisclosureDenied, "repository input has no path")
            })?;
            if !path_allowed(path, &grant.allowed_paths)
                || policy
                    .filesystem
                    .denied_names
                    .iter()
                    .any(|denied| path.split('/').any(|part| part == denied))
            {
                return Err(ModelError::new(
                    ErrorCode::DisclosureDenied,
                    "repository path is outside the disclosure grant",
                ));
            }
            Some(repository_category(path))
        }
        InputSourceKind::ToolResult => Some("tool_output"),
        InputSourceKind::ReviewerFeedback => Some("reviewer_feedback"),
    };
    if category.is_some_and(|category| {
        !grant
            .allowed_data_categories
            .iter()
            .any(|allowed| allowed == category)
    }) {
        return Err(ModelError::new(
            ErrorCode::DisclosureDenied,
            "input data category is outside the disclosure grant",
        ));
    }
    if let Some(path) = &input.source.path
        && input.source.kind != InputSourceKind::Repository
        && !path_allowed(path, &grant.allowed_paths)
    {
        return Err(ModelError::new(
            ErrorCode::DisclosureDenied,
            "input path is outside the disclosure grant",
        ));
    }
    Ok(())
}

fn path_allowed(path: &str, allowed: &[String]) -> bool {
    allowed.iter().any(|candidate| {
        if let Some(prefix) = candidate.strip_suffix('/') {
            path.starts_with(candidate) && path.len() > prefix.len()
        } else {
            path == candidate
        }
    })
}

fn repository_category(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    if lower.starts_with("tests/") || lower.contains("/tests/") {
        "tests"
    } else if lower.starts_with("docs/")
        || name.starts_with("readme")
        || matches!(
            name.rsplit_once('.').map(|(_, extension)| extension),
            Some("md" | "rst" | "txt")
        )
    {
        "documentation"
    } else {
        "source"
    }
}
