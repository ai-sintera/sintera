use std::fs;
use std::path::Path;

use sintera_domain::{DomainResult, TaskRole};
use sintera_harnesses::{HarnessContext, StructuredHarness};
use sintera_providers::{
    DeterministicProvider, Provider, ProviderMessage, ProviderMessageRole, ProviderRequest,
    ProviderResponse, ProviderWrite,
};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";

struct StubProvider {
    response: ProviderResponse,
}

impl Provider for StubProvider {
    fn name(&self) -> &str {
        "stub"
    }

    fn model(&self) -> &str {
        "stub-v1"
    }

    fn execute(
        &self,
        _request: &ProviderRequest,
        _worktree: &Path,
    ) -> DomainResult<ProviderResponse> {
        Ok(self.response.clone())
    }
}

fn context() -> HarnessContext {
    HarnessContext {
        run_id: "run-1".to_owned(),
        task_id: "task-1".to_owned(),
        session_id: "session-1".to_owned(),
        attempt: 1,
        brief: "Fix fixture".to_owned(),
        base_revision: BASE.to_owned(),
        candidate_revision: None,
        context: String::new(),
    }
}

#[test]
fn structured_harness_executes_planner_worker_and_reviewer() {
    let directory = std::env::temp_dir().join(format!("sintera-harness-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let provider = DeterministicProvider::new();
    let harness = StructuredHarness::new(&provider);

    let plan = harness
        .execute(TaskRole::Planner, context(), &directory)
        .unwrap();
    assert_eq!(plan.provider, "deterministic-fixture");
    assert_eq!(plan.model, "fixture-v1");
    assert!(plan.response.messages[0].content.contains("Plan"));

    let worker = harness
        .execute(TaskRole::Worker, context(), &directory)
        .unwrap();
    assert_eq!(worker.response.writes.len(), 1);

    let review = harness
        .execute(TaskRole::Reviewer, context(), &directory)
        .unwrap();
    assert!(review.response.review.is_some());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn role_inappropriate_provider_output_is_rejected() {
    let directory =
        std::env::temp_dir().join(format!("sintera-harness-invalid-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let provider = StubProvider {
        response: ProviderResponse {
            schema_version: "1.0".to_owned(),
            messages: vec![ProviderMessage {
                role: ProviderMessageRole::Assistant,
                content: "invalid planner write".to_owned(),
                tool_call_id: None,
            }],
            writes: vec![ProviderWrite {
                path: "escape.md".to_owned(),
                content: "not allowed for planner".to_owned(),
            }],
            review: None,
        },
    };
    let harness = StructuredHarness::new(&provider);
    assert!(
        harness
            .execute(TaskRole::Planner, context(), &directory)
            .is_err()
    );

    let provider = StubProvider {
        response: ProviderResponse {
            schema_version: "1.0".to_owned(),
            messages: vec![],
            writes: vec![],
            review: None,
        },
    };
    let harness = StructuredHarness::new(&provider);
    assert!(
        harness
            .execute(TaskRole::Reviewer, context(), &directory)
            .is_err()
    );
    assert!(
        harness
            .execute(TaskRole::Evaluator, context(), &directory)
            .is_err()
    );
    fs::remove_dir_all(directory).unwrap();
}
