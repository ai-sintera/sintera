use std::collections::{BTreeMap, BTreeSet};

use crate::{DomainError, DomainResult, ErrorCode, Task, TaskState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitReason {
    DependenciesPending(Vec<String>),
    DependenciesFailed(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct TaskGraph {
    tasks: BTreeMap<String, Task>,
    by_key: BTreeMap<String, String>,
    admission_order: Vec<String>,
}

impl TaskGraph {
    pub fn new(tasks: Vec<Task>) -> DomainResult<Self> {
        Self::build(tasks, true)
    }

    /// Rehydrate an already admitted graph without resetting durable states or attempts.
    pub fn restore(tasks: Vec<Task>) -> DomainResult<Self> {
        Self::build(tasks, false)
    }

    fn build(tasks: Vec<Task>, admission: bool) -> DomainResult<Self> {
        if tasks.is_empty() {
            return Err(DomainError::validation(
                "a Run must contain an explicit nonempty task graph",
            ));
        }

        let expected_run_id = tasks[0].run_id.clone();
        let mut by_id = BTreeMap::new();
        let mut by_key = BTreeMap::new();
        for task in tasks {
            if task.run_id != expected_run_id {
                return Err(DomainError::validation(
                    "every Task in a graph must belong to the same Run",
                ));
            }
            if admission && (task.state != TaskState::Pending || task.attempt != 0) {
                return Err(DomainError::validation(
                    "graph admission requires pending tasks with attempt zero",
                ));
            }
            if by_key.insert(task.key.clone(), task.id.clone()).is_some() {
                return Err(DomainError::new(
                    ErrorCode::DuplicateTaskKey,
                    format!("duplicate Task.key: {}", task.key),
                ));
            }
            if by_id.insert(task.id.clone(), task).is_some() {
                return Err(DomainError::validation(
                    "Task.id values must be unique within a graph",
                ));
            }
        }

        let keys: BTreeSet<String> = by_key.keys().cloned().collect();
        for task in by_id.values() {
            for dependency in &task.depends_on {
                if !keys.contains(dependency) {
                    return Err(DomainError::new(
                        ErrorCode::NotFound,
                        format!("Task {} depends on unknown key {dependency}", task.key),
                    ));
                }
            }
        }

        let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut indegree: BTreeMap<String, usize> = BTreeMap::new();
        let mut ready = BTreeSet::new();
        for task in by_id.values() {
            indegree.insert(task.key.clone(), task.depends_on.len());
            if task.depends_on.is_empty() {
                ready.insert(task.key.clone());
            }
            for dependency in &task.depends_on {
                dependents
                    .entry(dependency.clone())
                    .or_default()
                    .push(task.key.clone());
            }
        }

        let mut admission_order = Vec::with_capacity(by_id.len());
        while let Some(key) = ready.pop_first() {
            admission_order.push(key.clone());
            if let Some(children) = dependents.get(&key) {
                for child in children {
                    let remaining = indegree.get_mut(child).expect("graph key was validated");
                    *remaining -= 1;
                    if *remaining == 0 {
                        ready.insert(child.clone());
                    }
                }
            }
        }
        if admission_order.len() != by_id.len() {
            return Err(DomainError::new(
                ErrorCode::DependencyCycle,
                "Task dependency graph contains a cycle",
            ));
        }

        let mut graph = Self {
            tasks: by_id,
            by_key,
            admission_order,
        };
        if admission {
            for task in graph.tasks.values_mut() {
                if task.depends_on.is_empty() {
                    task.transition_to(TaskState::Ready)?;
                }
            }
        }

        Ok(graph)
    }

    pub fn tasks(&self) -> Vec<Task> {
        self.by_key
            .values()
            .map(|id| self.tasks.get(id).expect("graph ID was validated").clone())
            .collect()
    }

    pub fn admission_order(&self) -> Vec<String> {
        self.admission_order.clone()
    }

    pub fn ready_task_ids(&self) -> Vec<String> {
        self.by_key
            .values()
            .filter(|id| {
                self.tasks
                    .get(*id)
                    .is_some_and(|task| task.state == TaskState::Ready)
            })
            .cloned()
            .collect()
    }

    pub fn task(&self, task_id: &str) -> Option<&Task> {
        self.tasks.get(task_id)
    }

    pub fn waiting_reason(&self, task_id: &str) -> DomainResult<Option<WaitReason>> {
        let task = self.task(task_id).ok_or_else(|| {
            DomainError::new(ErrorCode::NotFound, format!("unknown Task.id: {task_id}"))
        })?;
        if !matches!(
            task.state,
            TaskState::Pending | TaskState::Blocked | TaskState::RetryWait
        ) {
            return Ok(None);
        }

        let mut failed = Vec::new();
        let mut pending = Vec::new();
        for dependency in &task.depends_on {
            let dependency_id = self
                .by_key
                .get(dependency)
                .expect("graph key was validated");
            let state = self
                .tasks
                .get(dependency_id)
                .expect("graph ID was validated")
                .state;
            if matches!(
                state,
                TaskState::Failed | TaskState::Blocked | TaskState::Cancelled
            ) {
                failed.push(dependency.clone());
            } else if state != TaskState::Succeeded {
                pending.push(dependency.clone());
            }
        }
        if !failed.is_empty() {
            return Ok(Some(WaitReason::DependenciesFailed(failed)));
        }
        if !pending.is_empty() {
            return Ok(Some(WaitReason::DependenciesPending(pending)));
        }
        Ok(None)
    }

    pub fn transition_task(&mut self, task_id: &str, next: TaskState) -> DomainResult<()> {
        if next == TaskState::Ready && self.waiting_reason(task_id)?.is_some() {
            return Err(DomainError::invalid_transition(
                "Task cannot become ready until every dependency succeeds",
            ));
        }
        self.task_mut(task_id)?.transition_to(next)?;
        self.refresh_dependencies();
        Ok(())
    }

    pub fn claim_task(
        &mut self,
        task_id: &str,
        lease_id: &str,
        session_id: &str,
    ) -> DomainResult<u64> {
        let attempt = self.task_mut(task_id)?.claim(lease_id, session_id)?;
        self.refresh_dependencies();
        Ok(attempt)
    }

    pub fn complete_task(&mut self, task_id: &str, result_id: &str) -> DomainResult<()> {
        self.task_mut(task_id)?.complete(result_id)?;
        self.refresh_dependencies();
        Ok(())
    }

    pub fn retry_task(&mut self, task_id: &str, recovery_budget: u32) -> DomainResult<()> {
        let result = self.task_mut(task_id)?.retry_or_fail(recovery_budget);
        self.refresh_dependencies();
        result
    }

    fn task_mut(&mut self, task_id: &str) -> DomainResult<&mut Task> {
        self.tasks.get_mut(task_id).ok_or_else(|| {
            DomainError::new(ErrorCode::NotFound, format!("unknown Task.id: {task_id}"))
        })
    }

    fn refresh_dependencies(&mut self) {
        loop {
            let states: BTreeMap<String, TaskState> = self
                .by_key
                .iter()
                .map(|(key, id)| {
                    let state = self.tasks.get(id).expect("graph ID was validated").state;
                    (key.clone(), state)
                })
                .collect();
            let mut changes = Vec::new();
            for (id, task) in &self.tasks {
                if task.state != TaskState::Pending {
                    continue;
                }
                let mut has_failed = false;
                let mut all_succeeded = true;
                for dependency in &task.depends_on {
                    match states.get(dependency).expect("graph key was validated") {
                        TaskState::Failed | TaskState::Blocked | TaskState::Cancelled => {
                            has_failed = true;
                            all_succeeded = false;
                        }
                        TaskState::Succeeded => {}
                        _ => all_succeeded = false,
                    }
                }
                let next = if has_failed {
                    Some(TaskState::Blocked)
                } else if all_succeeded {
                    Some(TaskState::Ready)
                } else {
                    None
                };
                if let Some(next) = next {
                    changes.push((id.clone(), next));
                }
            }
            if changes.is_empty() {
                break;
            }
            for (id, next) in changes {
                self.tasks
                    .get_mut(&id)
                    .expect("graph ID was validated")
                    .transition_to(next)
                    .expect("pending dependency transitions are valid");
            }
        }
    }
}
