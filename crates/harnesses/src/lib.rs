//! Structured planner, worker, and reviewer harnesses.

mod iterative;

pub use iterative::{
    ContentSanitizer, IterativeContext, IterativeEvent, IterativeFailure, IterativeHarness,
    IterativeLimits, IterativeMessage, IterativeRedaction, IterativeReview,
    IterativeReviewDecision, IterativeRoleOutput, IterativeRound, SanitizedContent,
};

use std::path::Path;

use sintera_domain::{DomainError, DomainResult, ErrorCode, TaskRole};
use sintera_providers::{Provider, ProviderRequest, ProviderResponse};

#[derive(Debug, Clone)]
pub struct HarnessContext {
    pub run_id: String,
    pub task_id: String,
    pub session_id: String,
    pub attempt: u64,
    pub brief: String,
    pub base_revision: String,
    pub candidate_revision: Option<String>,
    pub context: String,
}

#[derive(Debug, Clone)]
pub struct HarnessOutput {
    pub provider: String,
    pub model: String,
    pub response: ProviderResponse,
}

pub struct StructuredHarness<'a> {
    provider: &'a dyn Provider,
}

impl<'a> StructuredHarness<'a> {
    pub const fn new(provider: &'a dyn Provider) -> Self {
        Self { provider }
    }

    pub fn execute(
        &self,
        role: TaskRole,
        context: HarnessContext,
        worktree: &Path,
    ) -> DomainResult<HarnessOutput> {
        if role == TaskRole::Evaluator {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "structured local execution does not execute the evaluator role",
            ));
        }
        let request = ProviderRequest {
            schema_version: "1.0".to_owned(),
            run_id: context.run_id,
            task_id: context.task_id,
            session_id: context.session_id,
            attempt: context.attempt,
            role,
            harness: "structured".to_owned(),
            brief: context.brief,
            base_revision: context.base_revision,
            candidate_revision: context.candidate_revision,
            context: context.context,
        };
        request.validate()?;
        let response = self.provider.execute(&request, worktree)?;
        response.validate()?;
        validate_role_output(role, &response)?;
        Ok(HarnessOutput {
            provider: self.provider.name().to_owned(),
            model: self.provider.model().to_owned(),
            response,
        })
    }
}

fn validate_role_output(role: TaskRole, response: &ProviderResponse) -> DomainResult<()> {
    match role {
        TaskRole::Planner if response.writes.is_empty() && response.review.is_none() => Ok(()),
        TaskRole::Worker if !response.writes.is_empty() && response.review.is_none() => Ok(()),
        TaskRole::Reviewer if response.writes.is_empty() && response.review.is_some() => Ok(()),
        TaskRole::Planner | TaskRole::Worker | TaskRole::Reviewer => Err(DomainError::validation(
            "provider response does not satisfy its structured role contract",
        )),
        TaskRole::Evaluator => Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "evaluator output is outside T020 structured execution",
        )),
    }
}
