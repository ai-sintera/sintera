use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sintera_domain::{DomainError, DomainResult, ErrorCode, OffsetDateTime, Run};
use sintera_providers::BoundedCommand;

use crate::model::{CheckRecord, CheckStatus};

pub(crate) fn run(
    run: &Run,
    worktree: &Path,
    timeout: Duration,
    evaluated_at: OffsetDateTime,
) -> DomainResult<Vec<CheckRecord>> {
    let candidate = run
        .candidate_revision
        .as_deref()
        .ok_or_else(|| DomainError::validation("verification requires a pinned candidate"))?;
    let deadline = Instant::now()
        .checked_add(timeout)
        .unwrap_or_else(Instant::now);
    let outcome = run_candidate_shape(run, worktree, candidate, deadline);
    let mut finished_at = OffsetDateTime::now_utc();
    if finished_at < evaluated_at {
        finished_at = evaluated_at;
    }
    let status = if outcome.is_ok() {
        CheckStatus::Passed
    } else {
        CheckStatus::Failed
    };
    Ok(vec![CheckRecord::new(
        "candidate-shape",
        candidate,
        status,
        evaluated_at,
        finished_at,
    )])
}

fn run_candidate_shape(
    run: &Run,
    worktree: &Path,
    candidate: &str,
    deadline: Instant,
) -> Result<(), &'static str> {
    let head = run_git(worktree, &["rev-parse", "HEAD"], deadline)?;
    if String::from_utf8(head).map_err(|_| "non_utf8_head")?.trim() != candidate {
        return Err("candidate_head_mismatch");
    }
    run_git(
        worktree,
        &["cat-file", "-e", &format!("{candidate}^{{commit}}")],
        deadline,
    )?;
    let changed = run_git(
        worktree,
        &[
            "diff",
            "--name-only",
            "-z",
            &run.base_revision,
            candidate,
            "--",
        ],
        deadline,
    )?;
    let paths: Vec<&[u8]> = changed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .collect();
    if paths != [b"FIXTURE.md".as_slice()] {
        return Err("candidate_change_shape_mismatch");
    }
    run_git(
        worktree,
        &["cat-file", "-e", &format!("{candidate}:FIXTURE.md")],
        deadline,
    )?;
    Ok(())
}

fn run_git(
    worktree: &Path,
    arguments: &[&str],
    deadline: Instant,
) -> Result<Vec<u8>, &'static str> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err("process_timeout");
    }
    let program = git_program().ok_or("git_not_found")?;
    let output = BoundedCommand::new(
        program,
        arguments
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect(),
        worktree,
    )
    .map_err(|_| "command_rejected")?
    .with_environment(git_environment())
    .with_timeout(remaining)
    .with_output_limits(64 * 1024, 64 * 1024)
    .execute()
    .map_err(|error| match error.code() {
        ErrorCode::ProcessTimeout => "process_timeout",
        _ => "command_failed",
    })?;
    if !output.status.success() {
        return Err("git_exit_status");
    }
    Ok(output.stdout)
}

fn git_program() -> Option<PathBuf> {
    ["/usr/bin/git", "/bin/git"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

fn git_environment() -> BTreeMap<String, String> {
    [
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("HOME", "/nonexistent"),
        ("PATH", "/usr/bin:/bin"),
        ("LC_ALL", "C"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}
