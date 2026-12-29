use std::path::Path;

use sintera_domain::{DomainError, DomainResult, TaskRole};

use crate::{
    Provider, ProviderMessage, ProviderMessageRole, ProviderRequest, ProviderResponse,
    ProviderReview, ProviderWrite, ReviewDecision,
};

#[derive(Debug, Default)]
pub struct DeterministicProvider;

impl DeterministicProvider {
    pub const fn new() -> Self {
        Self
    }
}

impl Provider for DeterministicProvider {
    fn name(&self) -> &str {
        "deterministic-fixture"
    }

    fn model(&self) -> &str {
        "fixture-v1"
    }

    fn execute(
        &self,
        request: &ProviderRequest,
        _worktree: &Path,
    ) -> DomainResult<ProviderResponse> {
        request.validate()?;
        let mut response = ProviderResponse {
            schema_version: "1.0".to_owned(),
            messages: vec![],
            writes: vec![],
            review: None,
        };
        match request.role {
            TaskRole::Planner => {
                response.messages.push(ProviderMessage {
                    role: ProviderMessageRole::Assistant,
                    content: format!(
                        "Plan: inspect the brief, implement one guarded fixture change, then record review. Brief: {}",
                        request.brief
                    ),
                    tool_call_id: None,
                });
            }
            TaskRole::Worker => {
                response.messages.push(ProviderMessage {
                    role: ProviderMessageRole::Assistant,
                    content: "Updated FIXTURE.md in the assigned worktree.".to_owned(),
                    tool_call_id: None,
                });
                response.writes.push(ProviderWrite {
                    path: "FIXTURE.md".to_owned(),
                    content: format!("Fixture request: {}\n", request.brief),
                });
            }
            TaskRole::Reviewer => {
                response.messages.push(ProviderMessage {
                    role: ProviderMessageRole::Assistant,
                    content: "Reviewer harness output recorded; final independent verification remains pending."
                        .to_owned(),
                    tool_call_id: None,
                });
                response.review = Some(ProviderReview {
                    decision: ReviewDecision::Approved,
                    summary: "Deterministic reviewer fixture found the declared candidate and redacted patch."
                        .to_owned(),
                });
            }
            TaskRole::Evaluator => {
                return Err(DomainError::validation(
                    "deterministic fixture does not implement the evaluator role",
                ));
            }
        }
        response.validate()?;
        Ok(response)
    }
}
