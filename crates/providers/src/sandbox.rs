use std::os::unix::io::RawFd;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use sintera_domain::{DomainError, DomainResult, ErrorCode};

const OPTIMIZER_PATH: &str = "/opt/sintera/optimizer";
const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
const BPF_LD: u16 = 0x00;
const BPF_W: u16 = 0x00;
const BPF_ABS: u16 = 0x20;
const BPF_JMP: u16 = 0x05;
const BPF_JEQ: u16 = 0x10;
const BPF_K: u16 = 0x00;
const BPF_RET: u16 = 0x06;

#[repr(C)]
#[derive(Clone, Copy)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

/// Locate the exact sandbox runtime used for SkillOpt process isolation.
pub fn sandbox_executable() -> DomainResult<PathBuf> {
    for candidate in ["/usr/bin/bwrap", "/bin/bwrap"] {
        let path = Path::new(candidate);
        if path.exists() {
            return path.canonicalize().map_err(|_| {
                DomainError::new(
                    ErrorCode::NotFound,
                    "bubblewrap sandbox executable cannot be canonicalized",
                )
            });
        }
    }
    Err(DomainError::new(
        ErrorCode::NotFound,
        "SkillOpt isolation requires bubblewrap (bwrap)",
    ))
}

/// Own the temporary data descriptors until bubblewrap has copied their bytes.
#[derive(Debug)]
pub(crate) struct FdSet {
    fds: Vec<RawFd>,
    seccomp_fd: RawFd,
}

impl FdSet {
    fn from_training_files(files: &[(String, Vec<u8>)]) -> std::io::Result<Self> {
        let mut set = Self {
            fds: Vec::new(),
            seccomp_fd: -1,
        };
        for (_, bytes) in files {
            let name = std::ffi::CString::new("sintera-training").unwrap();
            // SAFETY: name is NUL-terminated and memfd_create has no path side effects.
            let fd = unsafe { libc::memfd_create(name.as_ptr(), 0) };
            if fd < 0 {
                return Err(std::io::Error::last_os_error());
            }
            set.fds.push(fd);
            write_fd(fd, bytes)?;
            // SAFETY: fd is a valid memfd descriptor owned by this set.
            if unsafe { libc::lseek(fd, 0, libc::SEEK_SET) } < 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        set.seccomp_fd = seccomp_fd()?;
        Ok(set)
    }

    fn arguments(&self) -> Vec<String> {
        self.fds.iter().map(|fd| fd.to_string()).collect()
    }
}

impl Drop for FdSet {
    fn drop(&mut self) {
        for fd in &self.fds {
            // SAFETY: each descriptor is owned by this set and is not used after Drop.
            unsafe { libc::close(*fd) };
        }
        if self.seccomp_fd >= 0 {
            // SAFETY: seccomp_fd is owned by this set.
            unsafe { libc::close(self.seccomp_fd) };
        }
    }
}

/// Build a mount/network-isolated command without a shell or inherited repository access.
pub fn wrap(
    program: &Path,
    arguments: &[String],
    staging_root: &Path,
    output_directory: &str,
    training_files: &[(String, Vec<u8>)],
) -> DomainResult<(PathBuf, Vec<String>, Arc<FdSet>)> {
    let sandbox = sandbox_executable()?;
    let staging_root = staging_root.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "sandbox staging root cannot be canonicalized",
        )
    })?;
    let program = program.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "sandbox optimizer cannot be canonicalized",
        )
    })?;
    if !staging_root.is_dir() || !program.is_file() || training_files.is_empty() {
        return Err(DomainError::validation(
            "sandbox requires staging, optimizer, and nonempty training files",
        ));
    }
    let output = relative_components(output_directory, true)?;
    let output_source = contained_path(&staging_root, &output)?;
    if !output_source.is_dir()
        || std::fs::read_dir(&output_source)
            .map_err(|_| DomainError::validation("sandbox output directory cannot be read"))?
            .next()
            .is_some()
    {
        return Err(policy_denied(
            "sandbox output directory must be empty before process launch",
        ));
    }
    let fds = FdSet::from_training_files(training_files)
        .map(Arc::new)
        .map_err(|error| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                format!("sandbox training data could not be staged: {error}"),
            )
        })?;
    let fd_arguments = fds.arguments();
    let mut wrapped = vec![
        "--die-with-parent".to_owned(),
        "--unshare-user-try".to_owned(),
        "--unshare-pid".to_owned(),
        "--unshare-ipc".to_owned(),
        "--unshare-uts".to_owned(),
        "--unshare-uts".to_owned(),
        "--cap-drop".to_owned(),
        "ALL".to_owned(),
        "--add-seccomp-fd".to_owned(),
        fds.seccomp_fd.to_string(),
        "--dir".to_owned(),
        "/opt/sintera".to_owned(),
        "--dir".to_owned(),
        "/etc".to_owned(),
        "--dir".to_owned(),
        "/sintera".to_owned(),
        "--dir".to_owned(),
        sandbox_path(&output)?,
        "--bind".to_owned(),
        output_source.to_string_lossy().into_owned(),
        sandbox_path(&output)?,
    ];
    for ((relative, _), fd) in training_files.iter().zip(fd_arguments) {
        let training = relative_components(relative, false)?;
        if is_prefix(&output, &training) {
            return Err(policy_denied(
                "sandbox output directory must not contain training files",
            ));
        }
        if training.len() > 1 {
            wrapped.extend([
                "--dir".to_owned(),
                sandbox_path(&training[..training.len() - 1])?,
            ]);
        }
        wrapped.extend(["--ro-bind-data".to_owned(), fd, sandbox_path(&training)?]);
    }
    wrapped.extend([
        "--ro-bind".to_owned(),
        "/usr".to_owned(),
        "/usr".to_owned(),
        "--symlink".to_owned(),
        "usr/bin".to_owned(),
        "/bin".to_owned(),
        "--symlink".to_owned(),
        "usr/lib".to_owned(),
        "/lib".to_owned(),
        "--symlink".to_owned(),
        "usr/lib64".to_owned(),
        "/lib64".to_owned(),
        "--proc".to_owned(),
        "/proc".to_owned(),
        "--ro-bind".to_owned(),
        program.to_string_lossy().into_owned(),
        OPTIMIZER_PATH.to_owned(),
    ]);
    if Path::new("/etc/ld.so.cache").is_file() {
        wrapped.extend([
            "--ro-bind".to_owned(),
            "/etc/ld.so.cache".to_owned(),
            "/etc/ld.so.cache".to_owned(),
        ]);
    }
    wrapped.extend([
        "--chdir".to_owned(),
        "/sintera".to_owned(),
        "--".to_owned(),
        OPTIMIZER_PATH.to_owned(),
    ]);
    wrapped.extend_from_slice(arguments);
    Ok((sandbox, wrapped, fds))
}

fn seccomp_fd() -> std::io::Result<RawFd> {
    let instructions = [
        SockFilter {
            code: BPF_LD | BPF_W | BPF_ABS,
            jt: 0,
            jf: 0,
            k: 0,
        },
        SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt: 0,
            jf: 1,
            k: libc::SYS_socket as u32,
        },
        SockFilter {
            code: BPF_RET | BPF_K,
            jt: 0,
            jf: 0,
            k: SECCOMP_RET_ERRNO | (libc::EPERM as u32 & 0x0000_ffff),
        },
        SockFilter {
            code: BPF_RET | BPF_K,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ALLOW,
        },
    ];
    let name = std::ffi::CString::new("sintera-seccomp").unwrap();
    // SAFETY: name is NUL-terminated and memfd_create has no path side effects.
    let fd = unsafe { libc::memfd_create(name.as_ptr(), 0) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let bytes = unsafe {
        std::slice::from_raw_parts(
            instructions.as_ptr().cast::<u8>(),
            std::mem::size_of::<SockFilter>() * instructions.len(),
        )
    };
    if let Err(error) = write_fd(fd, bytes) {
        // SAFETY: fd is owned by this function on its error path.
        unsafe { libc::close(fd) };
        return Err(error);
    }
    // SAFETY: fd is a valid memfd descriptor used for the seccomp program.
    if unsafe { libc::lseek(fd, 0, libc::SEEK_SET) } < 0 {
        // SAFETY: fd is owned by this function on its error path.
        unsafe { libc::close(fd) };
        return Err(std::io::Error::last_os_error());
    }
    Ok(fd)
}

fn write_fd(fd: RawFd, bytes: &[u8]) -> std::io::Result<()> {
    let mut remaining = bytes;
    while !remaining.is_empty() {
        // SAFETY: fd is valid, and remaining points to initialized bytes of the declared length.
        let written = unsafe { libc::write(fd, remaining.as_ptr().cast(), remaining.len()) };
        if written < 0 {
            return Err(std::io::Error::last_os_error());
        }
        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "training memfd write returned zero",
            ));
        }
        remaining = &remaining[written as usize..];
    }
    Ok(())
}

fn relative_components(path: &str, allow_empty: bool) -> DomainResult<Vec<String>> {
    let mut components = Vec::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(part) => {
                let part = part.to_string_lossy().into_owned();
                if part == ".sintera" || part == ".git" {
                    return Err(policy_denied(
                        "sandbox mounts must not expose registry or Git metadata",
                    ));
                }
                components.push(part);
            }
            _ if !allow_empty || !components.is_empty() => {
                return Err(policy_denied(
                    "sandbox paths must be relative and traversal-free",
                ));
            }
            _ => {}
        }
    }
    if components.is_empty() && !allow_empty {
        return Err(policy_denied("sandbox training path must be nonempty"));
    }
    if components.is_empty() && allow_empty {
        return Err(policy_denied(
            "sandbox output must have a dedicated parent directory",
        ));
    }
    Ok(components)
}

fn contained_path(root: &Path, components: &[String]) -> DomainResult<PathBuf> {
    let mut path = root.to_path_buf();
    for component in components {
        path.push(component);
        if std::fs::symlink_metadata(&path)
            .map_err(|_| {
                DomainError::new(
                    ErrorCode::NotFound,
                    "sandbox mount component is unavailable",
                )
            })?
            .file_type()
            .is_symlink()
        {
            return Err(policy_denied(
                "sandbox mount paths must not contain symlink components",
            ));
        }
    }
    let canonical = path.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "sandbox mount path cannot be canonicalized",
        )
    })?;
    let relative = canonical
        .strip_prefix(root)
        .map_err(|_| policy_denied("sandbox mount path escapes staging root"))?;
    if relative.components().any(|component| {
        matches!(component, Component::Normal(part) if part == ".sintera" || part == ".git")
    }) {
        return Err(policy_denied(
            "sandbox mount path resolves into registry or Git metadata",
        ));
    }
    Ok(canonical)
}

fn sandbox_path(components: &[String]) -> DomainResult<String> {
    if components.is_empty() {
        return Ok("/sintera".to_owned());
    }
    let mut path = PathBuf::from("/sintera");
    for component in components {
        path.push(component);
    }
    path.to_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| DomainError::validation("sandbox mount path must be UTF-8"))
}

fn is_prefix(prefix: &[String], path: &[String]) -> bool {
    prefix.len() <= path.len() && prefix.iter().zip(path).all(|(left, right)| left == right)
}

fn policy_denied(message: &str) -> DomainError {
    DomainError::new(ErrorCode::PolicyDenied, message)
}
