use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

use sintera_domain::{DomainError, DomainResult, ErrorCode};

use crate::sandbox::Sandbox;
use crate::{Provider, ProviderRequest, ProviderResponse};

const DEFAULT_STDOUT_LIMIT: usize = 1024 * 1024;
const DEFAULT_STDERR_LIMIT: usize = 64 * 1024;
const MAX_STDIN: usize = 1024 * 1024;

/// Trusted, fixed-command process boundary shared by providers and evaluator packs.
#[derive(Debug, Clone)]
pub struct BoundedCommand {
    program: PathBuf,
    arguments: Vec<String>,
    current_dir: PathBuf,
    environment: BTreeMap<String, String>,
    stdin: Vec<u8>,
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
    sandbox: Option<Arc<Sandbox>>,
}

#[derive(Debug)]
pub struct BoundedCommandOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl BoundedCommand {
    pub fn new(
        program: impl AsRef<Path>,
        arguments: Vec<String>,
        current_dir: impl AsRef<Path>,
    ) -> DomainResult<Self> {
        let program = program.as_ref().canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::NotFound,
                "command executable cannot be canonicalized",
            )
        })?;
        if !program.is_file() {
            return Err(DomainError::validation("command executable must be a file"));
        }
        let current_dir = current_dir.as_ref().canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::NotFound,
                "command working directory cannot be canonicalized",
            )
        })?;
        if !current_dir.is_dir() {
            return Err(DomainError::validation(
                "command working directory must be a directory",
            ));
        }
        Ok(Self {
            program,
            arguments,
            current_dir,
            environment: BTreeMap::new(),
            stdin: Vec::new(),
            timeout: Duration::from_secs(30),
            stdout_limit: DEFAULT_STDOUT_LIMIT,
            stderr_limit: DEFAULT_STDERR_LIMIT,
            sandbox: None,
        })
    }

    pub fn with_environment(mut self, environment: BTreeMap<String, String>) -> Self {
        self.environment = environment;
        self
    }

    pub fn with_stdin(mut self, stdin: Vec<u8>) -> Self {
        self.stdin = stdin;
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_output_limits(mut self, stdout_limit: usize, stderr_limit: usize) -> Self {
        self.stdout_limit = stdout_limit;
        self.stderr_limit = stderr_limit;
        self
    }

    /// Apply Landlock filesystem rules and seccomp network denial in the child process.
    /// Unsupported kernels fail before process launch.
    pub fn with_filesystem_sandbox(
        mut self,
        staging_root: impl AsRef<Path>,
        output_directory: &str,
        training_files: &[(String, Vec<u8>)],
    ) -> DomainResult<Self> {
        self.sandbox = Some(Sandbox::new(
            &self.program,
            staging_root.as_ref(),
            output_directory,
            training_files,
        )?);
        Ok(self)
    }

    pub fn execute(&self) -> DomainResult<BoundedCommandOutput> {
        if self.stdin.len() > MAX_STDIN {
            return Err(DomainError::validation(
                "command stdin exceeds its 1 MiB limit",
            ));
        }
        let mut command = Command::new(&self.program);
        command
            .args(&self.arguments)
            .current_dir(&self.current_dir)
            .env_clear()
            .envs(&self.environment)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(target_os = "linux")]
        if let Some(sandbox) = &self.sandbox {
            let sandbox = Arc::clone(sandbox);
            // SAFETY: the closure performs only descriptor/syscall operations in the forked child.
            unsafe { command.pre_exec(move || sandbox.apply()) };
        }

        let child = command.spawn().map_err(|error| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                format!("command process could not be spawned: {error}"),
            )
        })?;
        let mut guard = ChildGuard::new(child);
        let mut stdin = guard.child.stdin.take().ok_or_else(|| {
            DomainError::new(ErrorCode::ExecutionFailed, "command stdin is unavailable")
        })?;
        let mut stdout = guard.child.stdout.take().ok_or_else(|| {
            DomainError::new(ErrorCode::ExecutionFailed, "command stdout is unavailable")
        })?;
        let mut stderr = guard.child.stderr.take().ok_or_else(|| {
            DomainError::new(ErrorCode::ExecutionFailed, "command stderr is unavailable")
        })?;
        let input = self.stdin.clone();
        let stdin_handle = thread::spawn(move || stdin.write_all(&input));
        let stdout_limit = self.stdout_limit;
        let stdout_handle = thread::spawn(move || read_bounded(&mut stdout, stdout_limit));
        let stderr_limit = self.stderr_limit;
        let stderr_handle = thread::spawn(move || read_bounded(&mut stderr, stderr_limit));

        let deadline = Instant::now()
            .checked_add(self.timeout)
            .unwrap_or_else(Instant::now);
        let mut timed_out = false;
        let mut status: Option<ExitStatus> = None;
        let mut supervision_failed = false;
        loop {
            match guard.child.try_wait() {
                Ok(Some(exit)) => {
                    status = Some(exit);
                    if guard.terminate_descendants().is_err() {
                        supervision_failed = true;
                    }
                    break;
                }
                Ok(None) => {}
                Err(_) => {
                    supervision_failed = true;
                    guard.terminate();
                    break;
                }
            }
            let now = Instant::now();
            if now >= deadline {
                timed_out = true;
                guard.terminate();
                break;
            }
            thread::sleep(Duration::from_millis(5).min(deadline.saturating_duration_since(now)));
        }

        match guard.child.wait() {
            Ok(waited) => {
                status.get_or_insert(waited);
                guard.armed = false;
            }
            Err(_) => supervision_failed = true,
        }
        let stdin_result = stdin_handle.join();
        let stdout_result = stdout_handle.join();
        let stderr_result = stderr_handle.join();

        if timed_out {
            return Err(DomainError::new(
                ErrorCode::ProcessTimeout,
                "command exceeded its monotonic deadline; its process group was terminated",
            ));
        }
        let stdin_failed = match stdin_result {
            Ok(Ok(())) => false,
            Ok(Err(error)) => error.kind() != std::io::ErrorKind::BrokenPipe,
            Err(_) => true,
        };
        if supervision_failed || stdin_failed || stdout_result.is_err() || stderr_result.is_err() {
            return Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "command process I/O or supervision failed",
            ));
        }
        let stdout = stdout_result.unwrap().map_err(|_| {
            DomainError::new(ErrorCode::ExecutionFailed, "command stdout reader failed")
        })?;
        let stderr = stderr_result.unwrap().map_err(|_| {
            DomainError::new(ErrorCode::ExecutionFailed, "command stderr reader failed")
        })?;
        if stdout.exceeded || stderr.exceeded {
            return Err(DomainError::validation(
                "command exceeded its bounded stdout or stderr limit",
            ));
        }
        Ok(BoundedCommandOutput {
            status: status.expect("supervised command returned a status"),
            stdout: stdout.bytes,
            stderr: stderr.bytes,
        })
    }
}

#[derive(Debug)]
pub struct ProcessProvider {
    program: PathBuf,
    name: String,
    model: String,
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
}

impl ProcessProvider {
    pub fn new(
        program: impl AsRef<Path>,
        name: impl Into<String>,
        model: impl Into<String>,
    ) -> DomainResult<Self> {
        let program = program.as_ref().canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::NotFound,
                "provider executable cannot be canonicalized",
            )
        })?;
        if !program.is_file() {
            return Err(DomainError::validation(
                "provider executable must be a file",
            ));
        }
        let name = name.into();
        let model = model.into();
        if name.trim().is_empty() || model.trim().is_empty() {
            return Err(DomainError::validation(
                "provider name and model must be nonempty",
            ));
        }
        Ok(Self {
            program,
            name,
            model,
            timeout: Duration::from_secs(30),
            stdout_limit: DEFAULT_STDOUT_LIMIT,
            stderr_limit: DEFAULT_STDERR_LIMIT,
        })
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_output_limits(mut self, stdout_limit: usize, stderr_limit: usize) -> Self {
        self.stdout_limit = stdout_limit;
        self.stderr_limit = stderr_limit;
        self
    }

    fn execute_process(
        &self,
        request: &ProviderRequest,
        worktree: &Path,
    ) -> DomainResult<ProviderResponse> {
        request.validate()?;
        let output = BoundedCommand::new(&self.program, Vec::new(), worktree)?
            .with_stdin(request.to_json()?.into_bytes())
            .with_timeout(self.timeout)
            .with_output_limits(self.stdout_limit, self.stderr_limit)
            .execute()?;
        if !output.status.success() {
            return Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "provider process exited unsuccessfully; raw stderr was discarded",
            ));
        }
        let stdout = String::from_utf8(output.stdout)
            .map_err(|_| DomainError::validation("provider stdout is not UTF-8 JSON"))?;
        ProviderResponse::from_json(&stdout)
    }
}

impl Provider for ProcessProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn execute(
        &self,
        request: &ProviderRequest,
        worktree: &Path,
    ) -> DomainResult<ProviderResponse> {
        self.execute_process(request, worktree)
    }
}

#[derive(Debug)]
struct ChildGuard {
    child: Child,
    armed: bool,
}

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self { child, armed: true }
    }

    #[cfg(unix)]
    fn terminate_descendants(&self) -> DomainResult<()> {
        if !self.armed {
            return Ok(());
        }
        let pid = i32::try_from(self.child.id()).map_err(|_| {
            DomainError::new(ErrorCode::ExecutionFailed, "command pid is unsupported")
        })?;
        // SAFETY: process_group(0) made the child the leader of its distinct process group.
        let result = unsafe { libc::kill(-pid, libc::SIGKILL) };
        if result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
            Ok(())
        } else {
            Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "command descendants could not be terminated safely",
            ))
        }
    }

    #[cfg(not(unix))]
    fn terminate_descendants(&self) -> DomainResult<()> {
        Ok(())
    }

    #[cfg(unix)]
    fn terminate(&mut self) {
        if !self.armed {
            return;
        }
        if let Ok(pid) = i32::try_from(self.child.id()) {
            // SAFETY: the child was started in its own process group; negative pid signals that group.
            let result = unsafe { libc::kill(-pid, libc::SIGKILL) };
            if result != 0 {
                let _ = self.child.kill();
            }
        } else {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }

    #[cfg(not(unix))]
    fn terminate(&mut self) {
        if self.armed {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.terminate();
    }
}

#[derive(Debug)]
struct BoundedOutput {
    bytes: Vec<u8>,
    exceeded: bool,
}

fn read_bounded(reader: &mut impl Read, limit: usize) -> std::io::Result<BoundedOutput> {
    let mut bytes = Vec::with_capacity(limit.min(8192));
    let mut buffer = [0_u8; 8192];
    let mut total = 0_usize;
    let mut exceeded = false;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read);
        if total > limit {
            exceeded = true;
        }
        let remaining = limit.saturating_sub(bytes.len());
        bytes.extend_from_slice(&buffer[..read.min(remaining)]);
    }
    Ok(BoundedOutput { bytes, exceeded })
}
