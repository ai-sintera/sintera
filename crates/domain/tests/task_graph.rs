use sintera_domain::{ErrorCode, Task, TaskGraph, TaskRole, TaskState, WaitReason};

fn task(key: &str, dependencies: &[&str]) -> Task {
    Task::new(
        format!("id-{key}"),
        "run-1",
        key,
        format!("Task {key}"),
        dependencies
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        TaskRole::Worker,
    )
    .unwrap()
}

#[test]
fn graph_admission_is_deterministic_and_dependency_aware() {
    let first = TaskGraph::new(vec![
        task("child", &["middle"]),
        task("root-b", &[]),
        task("middle", &["root-a"]),
        task("root-a", &[]),
    ])
    .unwrap();
    let second = TaskGraph::new(vec![
        task("root-a", &[]),
        task("middle", &["root-a"]),
        task("root-b", &[]),
        task("child", &["middle"]),
    ])
    .unwrap();

    assert_eq!(first.admission_order(), second.admission_order());
    assert_eq!(first.ready_task_ids(), vec!["id-root-a", "id-root-b"]);
    let order = first.admission_order();
    let position = |key: &str| order.iter().position(|value| value == key).unwrap();
    assert!(position("root-a") < position("middle"));
    assert!(position("middle") < position("child"));
    assert_eq!(
        first.waiting_reason("id-middle").unwrap(),
        Some(WaitReason::DependenciesPending(vec!["root-a".to_owned()]))
    );
}

#[test]
fn graph_rejects_empty_duplicate_unknown_and_cyclic_inputs() {
    assert_eq!(
        TaskGraph::new(vec![]).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );
    assert_eq!(
        TaskGraph::new(vec![task("same", &[]), task("same", &[])])
            .unwrap_err()
            .code(),
        ErrorCode::DuplicateTaskKey
    );
    assert_eq!(
        TaskGraph::new(vec![task("known", &["missing"])])
            .unwrap_err()
            .code(),
        ErrorCode::NotFound
    );
    assert_eq!(
        TaskGraph::new(vec![task("self", &["self"])])
            .unwrap_err()
            .code(),
        ErrorCode::DependencyCycle
    );
    assert_eq!(
        TaskGraph::new(vec![task("a", &["b"]), task("b", &["a"])])
            .unwrap_err()
            .code(),
        ErrorCode::DependencyCycle
    );
}

#[test]
fn successful_dependencies_release_children_and_failures_block_descendants() {
    let mut graph = TaskGraph::new(vec![
        task("root", &[]),
        task("child", &["root"]),
        task("grandchild", &["child"]),
    ])
    .unwrap();

    graph
        .claim_task("id-root", "lease-root", "session-root")
        .unwrap();
    graph
        .transition_task("id-root", TaskState::Running)
        .unwrap();
    graph.complete_task("id-root", "result-root").unwrap();
    assert_eq!(graph.task("id-child").unwrap().state, TaskState::Ready);
    assert_eq!(
        graph.task("id-grandchild").unwrap().state,
        TaskState::Pending
    );
    assert_eq!(graph.waiting_reason("id-child").unwrap(), None);

    graph
        .claim_task("id-child", "lease-child", "session-child")
        .unwrap();
    graph
        .transition_task("id-child", TaskState::Running)
        .unwrap();
    graph
        .transition_task("id-child", TaskState::Failed)
        .unwrap();
    assert_eq!(
        graph.task("id-grandchild").unwrap().state,
        TaskState::Blocked
    );
    assert_eq!(
        graph.waiting_reason("id-grandchild").unwrap(),
        Some(WaitReason::DependenciesFailed(vec!["child".to_owned()]))
    );
}

#[test]
fn graph_claim_and_retry_use_the_same_domain_rules_as_direct_tasks() {
    let mut graph = TaskGraph::new(vec![task("only", &[])]).unwrap();
    assert_eq!(
        graph.claim_task("id-only", "lease-1", "session-1").unwrap(),
        1
    );
    graph
        .transition_task("id-only", TaskState::Running)
        .unwrap();
    graph.retry_task("id-only", 0).unwrap_err();
    assert_eq!(graph.task("id-only").unwrap().state, TaskState::Failed);
    assert_eq!(graph.task("id-only").unwrap().attempt, 1);
}

#[test]
fn graph_cannot_force_a_task_ready_before_or_after_failed_dependencies() {
    let mut pending = TaskGraph::new(vec![task("root", &[]), task("child", &["root"])]).unwrap();
    assert_eq!(
        pending
            .transition_task("id-child", TaskState::Ready)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidTransition
    );
    assert_eq!(pending.task("id-child").unwrap().state, TaskState::Pending);

    let mut blocked = TaskGraph::new(vec![task("root", &[]), task("child", &["root"])]).unwrap();
    blocked
        .transition_task("id-root", TaskState::Cancelled)
        .unwrap();
    assert_eq!(blocked.task("id-child").unwrap().state, TaskState::Blocked);
    assert_eq!(
        blocked
            .transition_task("id-child", TaskState::Ready)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidTransition
    );
    assert_eq!(blocked.task("id-child").unwrap().state, TaskState::Blocked);
}

#[test]
fn graph_restores_durable_attempts_without_re_admitting_or_resetting_them() {
    let mut graph = TaskGraph::new(vec![task("root", &[]), task("child", &["root"])]).unwrap();
    graph
        .claim_task("id-root", "lease-root", "session-root")
        .unwrap();
    graph
        .transition_task("id-root", TaskState::Running)
        .unwrap();
    graph.retry_task("id-root", 1).unwrap();
    graph.transition_task("id-root", TaskState::Ready).unwrap();

    let restored = TaskGraph::restore(graph.tasks()).unwrap();
    assert_eq!(restored.admission_order(), graph.admission_order());
    assert_eq!(
        restored.task("id-root").unwrap(),
        graph.task("id-root").unwrap()
    );
    assert_eq!(restored.task("id-root").unwrap().attempt, 1);
    assert_eq!(restored.task("id-child").unwrap().state, TaskState::Pending);
    assert_eq!(restored.ready_task_ids(), vec!["id-root"]);
}

#[test]
fn graph_rejects_tasks_from_different_runs() {
    let other_run = Task::new(
        "id-other",
        "run-2",
        "other",
        "other run task",
        vec!["root".to_owned()],
        TaskRole::Worker,
    )
    .unwrap();
    assert_eq!(
        TaskGraph::new(vec![task("root", &[]), other_run])
            .unwrap_err()
            .code(),
        ErrorCode::ContractValidationFailed
    );
}

#[test]
fn graph_success_uses_the_guarded_completion_path() {
    let mut graph = TaskGraph::new(vec![task("only", &[])]).unwrap();
    graph.claim_task("id-only", "lease-1", "session-1").unwrap();
    graph
        .transition_task("id-only", TaskState::Running)
        .unwrap();
    assert_eq!(
        graph
            .transition_task("id-only", TaskState::Succeeded)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidTransition
    );
    assert_eq!(graph.task("id-only").unwrap().state, TaskState::Running);
    graph.complete_task("id-only", "result-1").unwrap();
    assert_eq!(graph.task("id-only").unwrap().state, TaskState::Succeeded);
}
