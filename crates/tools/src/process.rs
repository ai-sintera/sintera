use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_domain::{CommandPolicy, ErrorCode, ExecutionPolicy, hex};
use sintera_providers::{
    BoundedCommand, BoundedCommandOutput, CancellationToken, ProcessTermination,
};
use sintera_worktree::Worktree;

use crate::filesystem::ensure_directory;
use crate::path::{GuardedRoot, PathAccess, PathKind, SafePath, validate_path};

#[derive(Debug)]
pub(crate) struct ProcessOutput {
    pub data: Value,
    pub succeeded: bool,
}

pub(crate) fn verify_command_filesystem(
    root: &GuardedRoot,
    policy: &ExecutionPolicy,
) -> Result<(), &'static str> {
    let mut pending = vec![root.path().to_path_buf()];
    let mut visited = 0_u64;
    while let Some(directory) = pending.pop() {
        let depth = directory
            .strip_prefix(root.path())
            .map_err(|_| "path_escape")?
            .components()
            .count();
        if depth > 32 {
            return Err("command_denied");
        }
        let entries = fs::read_dir(&directory).map_err(|_| "command_denied")?;
        for entry in entries {
            let entry = entry.map_err(|_| "command_denied")?;
            visited += 1;
            if visited > 4096 {
                return Err("command_denied");
            }
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "unsafe_filename")?;
            let file_type = entry.file_type().map_err(|_| "link_escape")?;
            if file_type.is_symlink() {
                return Err("link_escape");
            }
            if directory == root.path() && name.eq_ignore_ascii_case(".git") {
                continue;
            }
            if name.eq_ignore_ascii_case(".git") {
                return Err("git_metadata_denied");
            }
            let credential = name.eq_ignore_ascii_case(".env")
                || name.to_ascii_lowercase().starts_with(".env.")
                || name.eq_ignore_ascii_case("credentials.json");
            if credential
                || policy
                    .filesystem
                    .denied_names
                    .iter()
                    .any(|denied| denied.eq_ignore_ascii_case(&name))
            {
                return Err(if credential {
                    "credential_path"
                } else {
                    "unsafe_filename"
                });
            }
            let metadata = entry.metadata().map_err(|_| "command_denied")?;
            if file_type.is_file() && metadata.nlink() != 1 {
                return Err("hard_link");
            }
            if file_type.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    Ok(())
}

pub(crate) fn verify_executable_identity(command: &CommandPolicy) -> Result<(), &'static str> {
    let path = Path::new(&command.executable)
        .canonicalize()
        .map_err(|_| "command_denied")?;
    let metadata = fs::metadata(&path).map_err(|_| "command_denied")?;
    if !metadata.is_file() || metadata.len() > 128 * 1024 * 1024 {
        return Err("command_denied");
    }
    let file = fs::File::open(path).map_err(|_| "command_denied")?;
    let mut reader = file.take(128 * 1024 * 1024 + 1);
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let read = reader.read(&mut buffer).map_err(|_| "command_denied")?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > 128 * 1024 * 1024 {
            return Err("command_denied");
        }
        hasher.update(&buffer[..read]);
    }
    if hex(&hasher.finalize()) != command.executable_sha256 {
        return Err("command_denied");
    }
    Ok(())
}

pub(crate) fn command(
    root: &GuardedRoot,
    command: &CommandPolicy,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
) -> Result<ProcessOutput, &'static str> {
    verify_executable_identity(command)?;
    verify_command_filesystem(root, policy)?;
    let write_roots = command_write_roots(root, policy)?;
    let output_limit = command
        .max_output_bytes
        .min(policy.limits.max_tool_output_bytes) as usize;
    let process = BoundedCommand::new(
        &command.executable,
        command.fixed_arguments.clone(),
        root.path(),
    )
    .map_err(|_| "command_denied")?
    .with_environment(command.environment.clone())
    .with_timeout(Duration::from_secs(command.timeout_seconds))
    .with_output_limits(output_limit, output_limit)
    .with_command_sandbox(root.path(), &write_roots)
    .map_err(|_| "sandbox_unsupported")?;
    let output = process
        .execute_cancellable(Some(cancellation))
        .map_err(process_reason)?;
    if output.termination == ProcessTermination::OutputLimitExceeded {
        return Err("output_limit_exceeded");
    }
    let stdout = String::from_utf8(output.stdout).map_err(|_| "non_utf8_output")?;
    let stderr = String::from_utf8(output.stderr).map_err(|_| "non_utf8_output")?;
    let succeeded = output.status.success();
    Ok(ProcessOutput {
        data: json!({
            "id": command.id,
            "exit_code": output.status.code(),
            "stdout": stdout,
            "stderr": stderr,
            "truncated": false,
            "reason_code": if succeeded { "allowed" } else { "command_failed" },
        }),
        succeeded,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedCommandFailure {
    reason: &'static str,
}

impl FixedCommandFailure {
    pub const fn reason(&self) -> &'static str {
        self.reason
    }
}

#[derive(Debug)]
pub struct FixedCommandOutput {
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub termination: ProcessTermination,
}

/// Execute an independently selected evaluator command without JSON-to-argv mapping or a shell.
/// The returned bytes remain inside the trusted evaluator until it hashes and redacts diagnostics.
pub fn execute_evaluator_command(
    worktree: &Worktree,
    command: &CommandPolicy,
    working_directory: &str,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
) -> Result<FixedCommandOutput, FixedCommandFailure> {
    let root = GuardedRoot::new(worktree).map_err(fixed_failure)?;
    let directory = validate_path(
        working_directory,
        policy,
        PathAccess::Read,
        PathKind::FileOrDirectory,
    )
    .map_err(fixed_failure)?;
    root.precheck(&directory, PathKind::FileOrDirectory)
        .map_err(fixed_failure)?;
    verify_executable_identity(command).map_err(fixed_failure)?;
    verify_command_filesystem(&root, policy).map_err(fixed_failure)?;
    let write_roots = command_write_roots(&root, policy).map_err(fixed_failure)?;
    let output_limit = command
        .max_output_bytes
        .min(policy.limits.max_tool_output_bytes) as usize;
    let current_directory = if directory.is_root {
        root.path().to_path_buf()
    } else {
        root.path().join(&directory.relative)
    };
    let process = BoundedCommand::new(
        &command.executable,
        command.fixed_arguments.clone(),
        current_directory,
    )
    .map_err(|_| fixed_failure("command_denied"))?
    .with_environment(command.environment.clone())
    .with_timeout(Duration::from_secs(
        command
            .timeout_seconds
            .min(policy.limits.max_command_seconds),
    ))
    .with_output_limits(output_limit, output_limit)
    .with_evaluator_sandbox(root.path(), &write_roots)
    .map_err(fixed_failure_domain)?;
    let output = process
        .execute_cancellable(Some(cancellation))
        .map_err(fixed_failure_domain)?;
    Ok(FixedCommandOutput {
        exit_code: output.status.code(),
        stdout: output.stdout,
        stderr: output.stderr,
        termination: output.termination,
    })
}

fn fixed_failure(reason: &'static str) -> FixedCommandFailure {
    FixedCommandFailure { reason }
}

fn fixed_failure_domain(error: sintera_domain::DomainError) -> FixedCommandFailure {
    fixed_failure(process_reason(error))
}

pub(crate) fn git_inspect(
    worktree: &Worktree,
    operation: &str,
    maximum: u64,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
) -> Result<Value, &'static str> {
    let mut arguments = git_arguments();
    match operation {
        "head" => arguments.extend(["rev-parse".into(), "HEAD".into()]),
        "status" => arguments.extend([
            "status".into(),
            "--porcelain=v1".into(),
            "--untracked-files=all".into(),
            "--no-renames".into(),
        ]),
        "log" => arguments.extend([
            "log".into(),
            "-n".into(),
            maximum.to_string(),
            "--format=%H".into(),
        ]),
        _ => return Err("invalid_arguments"),
    }
    let output = run_git(worktree, arguments, policy, cancellation)?;
    let stdout = String::from_utf8(output.stdout).map_err(|_| "non_utf8_output")?;
    Ok(json!({"operation": operation, "stdout": stdout, "truncated": false}))
}

pub(crate) fn git_diff(
    worktree: &Worktree,
    base_revision: &str,
    path: &SafePath,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
) -> Result<Value, &'static str> {
    if base_revision != worktree.base_revision() {
        return Err("candidate_mismatch");
    }
    let mut arguments = git_arguments();
    arguments.extend([
        "diff".into(),
        "--no-color".into(),
        "--no-ext-diff".into(),
        "--no-textconv".into(),
        base_revision.into(),
        "--".into(),
        path.text.clone(),
    ]);
    let output = run_git(worktree, arguments, policy, cancellation)?;
    let diff = String::from_utf8(output.stdout).map_err(|_| "non_utf8_output")?;
    Ok(json!({
        "base_revision": base_revision,
        "path": path.text,
        "diff": diff,
        "truncated": false,
    }))
}

fn run_git(
    worktree: &Worktree,
    arguments: Vec<String>,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
) -> Result<BoundedCommandOutput, &'static str> {
    let program = if Path::new("/usr/bin/git").is_file() {
        "/usr/bin/git"
    } else {
        "/bin/git"
    };
    let (git_dir, common_dir) = worktree
        .git_metadata_paths()
        .map_err(|_| "git_metadata_denied")?;
    let output_limit = policy.limits.max_tool_output_bytes.min(65_536) as usize;
    let process = BoundedCommand::new(program, arguments, worktree.path())
        .map_err(|_| "command_denied")?
        .with_environment(git_environment())
        .with_timeout(Duration::from_secs(
            policy.limits.max_command_seconds.min(30),
        ))
        .with_output_limits(output_limit, output_limit)
        .with_worktree_sandbox(worktree.path(), &[], &[git_dir, common_dir])
        .map_err(|_| "sandbox_unsupported")?;
    let output = process
        .execute_cancellable(Some(cancellation))
        .map_err(process_reason)?;
    if output.termination == ProcessTermination::OutputLimitExceeded {
        return Err("output_limit_exceeded");
    }
    if !output.status.success() {
        return Err("command_failed");
    }
    Ok(output)
}

fn git_arguments() -> Vec<String> {
    [
        "--no-optional-locks",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.pager=cat",
        "--no-pager",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn git_environment() -> BTreeMap<String, String> {
    [
        ("PATH", "/usr/bin:/bin"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_ASKPASS", "/bin/false"),
        ("SSH_ASKPASS", "/bin/false"),
        ("GIT_SSH_COMMAND", "/bin/false"),
        ("GIT_ALLOW_PROTOCOL", "file"),
        ("GIT_OPTIONAL_LOCKS", "0"),
        ("LC_ALL", "C"),
    ]
    .into_iter()
    .map(|(name, value)| (name.into(), value.into()))
    .collect()
}

fn command_write_roots(
    root: &GuardedRoot,
    policy: &ExecutionPolicy,
) -> Result<Vec<PathBuf>, &'static str> {
    let mut output = Vec::new();
    for configured in &policy.filesystem.write_roots {
        let configured = if configured == "." {
            ".".to_owned()
        } else {
            configured.trim_end_matches('/').to_owned()
        };
        let path = validate_path(
            &configured,
            policy,
            PathAccess::Write,
            PathKind::FileOrDirectory,
        )?;
        ensure_directory(root, &path)?;
        output.push(if path.is_root {
            root.path().to_path_buf()
        } else {
            root.path().join(path.relative)
        });
    }
    Ok(output)
}

fn process_reason(error: sintera_domain::DomainError) -> &'static str {
    match error.code() {
        ErrorCode::ProcessTimeout => "timeout",
        ErrorCode::Cancelled => "cancelled",
        ErrorCode::PolicyDenied => "sandbox_unsupported",
        _ => "io_failed",
    }
}
