use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use sintera_domain::{DomainError, DomainResult, ErrorCode};

const FS_EXECUTE: u64 = 1 << 0;
const FS_WRITE_FILE: u64 = 1 << 1;
const FS_READ_FILE: u64 = 1 << 2;
const FS_READ_DIR: u64 = 1 << 3;
const FS_REMOVE_DIR: u64 = 1 << 4;
const FS_REMOVE_FILE: u64 = 1 << 5;
const FS_MAKE_DIR: u64 = 1 << 7;
const FS_MAKE_REG: u64 = 1 << 8;
const FS_REFER: u64 = 1 << 13;
const FS_TRUNCATE: u64 = 1 << 14;
const FS_READ_ONLY: u64 = FS_EXECUTE | FS_READ_FILE | FS_READ_DIR;
const FS_READ_FILE_ONLY: u64 = FS_EXECUTE | FS_READ_FILE;
const FS_RUNTIME_FILE: u64 = FS_EXECUTE | FS_READ_FILE | FS_WRITE_FILE;
const FS_TRAVERSE: u64 = FS_EXECUTE | FS_READ_DIR;
const FS_RUNTIME: u64 = FS_READ_ONLY | FS_WRITE_FILE;
const FS_STAGING: u64 = FS_READ_ONLY
    | FS_WRITE_FILE
    | FS_REMOVE_DIR
    | FS_REMOVE_FILE
    | FS_MAKE_DIR
    | FS_MAKE_REG
    | FS_REFER
    | FS_TRUNCATE;
const LANDLOCK_RULE_PATH_BENEATH: u64 = 1;
const PR_SET_NO_NEW_PRIVS: libc::c_int = 38;
const PR_SET_SECCOMP: libc::c_int = 22;
const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
const BPF_LD: u16 = 0x00;
const BPF_W: u16 = 0x00;
const BPF_ABS: u16 = 0x20;
const BPF_JMP: u16 = 0x05;
const BPF_JEQ: u16 = 0x10;
const BPF_K: u16 = 0x00;
const BPF_RET: u16 = 0x06;

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
}

#[repr(C)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: libc::c_int,
}

#[derive(Debug)]
struct PathRule {
    access: u64,
    fd: libc::c_int,
}

/// Kernel-enforced filesystem, descriptor, and network isolation for untrusted commands.
#[derive(Debug)]
pub struct Sandbox {
    rules: Vec<PathRule>,
}

impl Sandbox {
    pub fn new(
        program: &Path,
        staging_root: &Path,
        output_directory: &str,
        training_files: &[(String, Vec<u8>)],
    ) -> DomainResult<Arc<Self>> {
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
        let mut paths = BTreeMap::new();
        paths.insert(output_source, FS_STAGING);
        paths.insert(program, FS_RUNTIME_FILE);
        for (relative, _) in training_files {
            let components = relative_components(relative, false)?;
            if is_prefix(&output, &components) {
                return Err(policy_denied(
                    "sandbox output directory must not contain training files",
                ));
            }
            let source = contained_path(&staging_root, &components)?;
            let metadata = std::fs::symlink_metadata(&source).map_err(|_| {
                DomainError::new(ErrorCode::NotFound, "training file is unavailable")
            })?;
            paths.insert(
                source,
                if metadata.is_dir() {
                    FS_READ_ONLY
                } else {
                    FS_READ_FILE_ONLY
                },
            );
        }
        for path in [
            "/lib",
            "/lib64",
            "/usr/lib",
            "/usr/lib64",
            "/usr/local/lib",
            "/usr/local/lib64",
            "/etc/ld.so.cache",
            "/proc/self",
        ] {
            let path = PathBuf::from(path);
            if path.exists() {
                let access = if path == Path::new("/etc/ld.so.cache") {
                    FS_RUNTIME_FILE
                } else {
                    FS_RUNTIME
                };
                paths.insert(path, access);
            }
        }
        Self::from_paths(paths)
    }

    /// Build a read-only worktree sandbox with explicit writable roots and read-only Git metadata.
    /// Root-wide writes are split across existing top-level entries so the assigned `.git` control
    /// file and creation of replacement metadata remain read-only.
    pub fn for_worktree(
        program: &Path,
        worktree: &Path,
        write_roots: &[PathBuf],
        metadata_paths: &[PathBuf],
    ) -> DomainResult<Arc<Self>> {
        let worktree = worktree.canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::NotFound,
                "command worktree cannot be canonicalized",
            )
        })?;
        let program = program.canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::NotFound,
                "command executable cannot be canonicalized",
            )
        })?;
        if !worktree.is_dir() || !program.is_file() {
            return Err(DomainError::validation(
                "command sandbox requires a real worktree and executable",
            ));
        }
        let mut paths = BTreeMap::new();
        paths.insert(worktree.clone(), FS_READ_ONLY);
        paths.insert(program, FS_RUNTIME_FILE);
        for metadata in metadata_paths {
            let metadata = metadata.canonicalize().map_err(|_| {
                DomainError::new(
                    ErrorCode::PolicyDenied,
                    "Git metadata cannot be canonicalized",
                )
            })?;
            if !metadata.is_dir() {
                return Err(DomainError::new(
                    ErrorCode::PolicyDenied,
                    "Git metadata sandbox paths must be real directories",
                ));
            }
            paths.insert(metadata, FS_READ_ONLY);
        }
        for root in write_roots {
            let root = root.canonicalize().map_err(|_| {
                DomainError::new(
                    ErrorCode::PolicyDenied,
                    "writable command root is unavailable",
                )
            })?;
            if !root.starts_with(&worktree)
                || root.components().any(|component| {
                    matches!(component, Component::Normal(name) if name.to_str().is_some_and(|name| name.eq_ignore_ascii_case(".git")))
                })
            {
                return Err(policy_denied(
                    "writable command root escapes the worktree or enters Git metadata",
                ));
            }
            if !root.is_dir() {
                return Err(policy_denied(
                    "writable command root must be a real directory",
                ));
            }
            if root == worktree {
                let entries = std::fs::read_dir(&root).map_err(|_| {
                    policy_denied("worktree root cannot be enumerated for command confinement")
                })?;
                for entry in entries {
                    let entry = entry.map_err(|_| {
                        policy_denied("worktree entry cannot be inspected for command confinement")
                    })?;
                    let file_type = entry.file_type().map_err(|_| {
                        policy_denied("worktree entry type cannot be inspected safely")
                    })?;
                    if file_type.is_symlink()
                        || entry.file_name().to_str().is_none_or(|name| {
                            name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case(".env")
                        })
                    {
                        continue;
                    }
                    let access = if file_type.is_dir() {
                        FS_STAGING
                    } else {
                        FS_READ_FILE_ONLY | FS_WRITE_FILE | FS_TRUNCATE
                    };
                    paths.insert(entry.path(), access);
                }
            } else {
                paths.insert(root, FS_STAGING);
            }
        }
        for path in [
            "/lib",
            "/lib64",
            "/usr/lib",
            "/usr/lib64",
            "/usr/local/lib",
            "/usr/local/lib64",
            "/etc/ld.so.cache",
            "/proc/self",
            "/dev/null",
        ] {
            let path = PathBuf::from(path);
            if path.exists() {
                let access = if matches!(path.to_str(), Some("/etc/ld.so.cache" | "/dev/null")) {
                    FS_RUNTIME_FILE
                } else {
                    FS_RUNTIME
                };
                paths.insert(path, access);
            }
        }
        let targets = paths.keys().cloned().collect::<Vec<_>>();
        for target in targets {
            for ancestor in target.ancestors().skip(1) {
                paths.entry(ancestor.to_path_buf()).or_insert(FS_TRAVERSE);
            }
        }
        Self::from_paths(paths)
    }

    pub(crate) fn for_command(
        program: &Path,
        worktree: &Path,
        write_roots: &[PathBuf],
    ) -> DomainResult<Arc<Self>> {
        Self::for_command_impl(program, worktree, write_roots, false)
    }

    /// Evaluator checks use a fresh candidate worktree and a pinned executable outside that worktree.
    /// Only that executable's dedicated toolchain runtime is added, read-only. General /usr/bin or /bin
    /// directories are never exposed as an executable search path by this expansion.
    pub fn for_evaluator(
        program: &Path,
        worktree: &Path,
        write_roots: &[PathBuf],
    ) -> DomainResult<Arc<Self>> {
        Self::for_command_impl(program, worktree, write_roots, true)
    }

    fn for_command_impl(
        program: &Path,
        worktree: &Path,
        write_roots: &[PathBuf],
        evaluator_runtime: bool,
    ) -> DomainResult<Arc<Self>> {
        let worktree = worktree.canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::NotFound,
                "command worktree cannot be canonicalized",
            )
        })?;
        let program = program.canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::NotFound,
                "command executable cannot be canonicalized",
            )
        })?;
        if !worktree.is_dir() || !program.is_file() {
            return Err(DomainError::validation(
                "command sandbox requires a real worktree and executable",
            ));
        }
        let mut paths = BTreeMap::new();
        paths.insert(worktree.clone(), FS_TRAVERSE);
        paths.insert(program.clone(), FS_RUNTIME_FILE);
        let entries = std::fs::read_dir(&worktree)
            .map_err(|_| policy_denied("command worktree cannot be enumerated for confinement"))?;
        for entry in entries {
            let entry = entry.map_err(|_| policy_denied("command worktree entry is unreadable"))?;
            let file_type = entry
                .file_type()
                .map_err(|_| policy_denied("command worktree entry type is unavailable"))?;
            if file_type.is_symlink()
                || entry.file_name().to_str().is_none_or(|name| {
                    name.eq_ignore_ascii_case(".git")
                        || name.eq_ignore_ascii_case(".env")
                        || name.to_ascii_lowercase().starts_with(".env.")
                        || name.eq_ignore_ascii_case("credentials.json")
                })
            {
                continue;
            }
            let access = if file_type.is_dir() {
                FS_READ_ONLY
            } else {
                FS_READ_FILE_ONLY
            };
            paths.insert(entry.path(), access);
        }
        for root in write_roots {
            let root = root.canonicalize().map_err(|_| {
                DomainError::new(
                    ErrorCode::PolicyDenied,
                    "writable command root is unavailable",
                )
            })?;
            if !root.starts_with(&worktree) || !root.is_dir() {
                return Err(policy_denied(
                    "writable command root must be a real directory inside the worktree",
                ));
            }
            if root == worktree {
                let entries = std::fs::read_dir(&root)
                    .map_err(|_| policy_denied("writable worktree root cannot be enumerated"))?;
                for entry in entries {
                    let entry =
                        entry.map_err(|_| policy_denied("writable entry is unavailable"))?;
                    let file_type = entry
                        .file_type()
                        .map_err(|_| policy_denied("writable entry type is unavailable"))?;
                    if file_type.is_symlink()
                        || entry.file_name().to_str().is_none_or(|name| {
                            name.eq_ignore_ascii_case(".git")
                                || name.eq_ignore_ascii_case(".env")
                                || name.to_ascii_lowercase().starts_with(".env.")
                                || name.eq_ignore_ascii_case("credentials.json")
                        })
                    {
                        continue;
                    }
                    let access = if file_type.is_dir() {
                        FS_STAGING
                    } else {
                        FS_READ_FILE_ONLY | FS_WRITE_FILE | FS_TRUNCATE
                    };
                    paths.insert(entry.path(), access);
                }
            } else {
                paths.insert(root, FS_STAGING);
            }
        }
        for path in [
            "/lib",
            "/lib64",
            "/usr/lib",
            "/usr/lib64",
            "/usr/local/lib",
            "/usr/local/lib64",
            "/etc/ld.so.cache",
            "/proc/self",
            "/dev/null",
        ] {
            let path = PathBuf::from(path);
            if path.exists() {
                let access = if matches!(path.to_str(), Some("/etc/ld.so.cache" | "/dev/null")) {
                    FS_RUNTIME_FILE
                } else {
                    FS_RUNTIME
                };
                paths.insert(path, access);
            }
        }
        if evaluator_runtime {
            // Candidate code must not replace the pinned interpreter/compiler while it is executing.
            paths.insert(program.clone(), FS_READ_FILE_ONLY);
            for path in [
                "/lib",
                "/lib64",
                "/usr/lib",
                "/usr/lib64",
                "/usr/local/lib",
                "/usr/local/lib64",
                "/usr/libexec",
                "/etc/ld.so.cache",
                "/etc/ssl",
            ] {
                let path = PathBuf::from(path);
                if path.exists() {
                    let access = if path.is_dir() {
                        FS_READ_ONLY
                    } else {
                        FS_READ_FILE_ONLY
                    };
                    paths.insert(path, access);
                }
            }
            for path in [
                "/usr/bin/cc",
                "/usr/bin/gcc",
                "/usr/bin/c++",
                "/usr/bin/as",
                "/usr/bin/ld",
            ] {
                let path = Path::new(path);
                if let Ok(canonical) = path.canonicalize()
                    && canonical.is_file()
                {
                    paths.insert(canonical, FS_READ_FILE_ONLY);
                }
            }
            if let Some(parent) = program.parent()
                && !matches!(
                    parent.to_str(),
                    Some("/usr/bin" | "/bin" | "/usr/local/bin")
                )
            {
                paths.insert(parent.to_path_buf(), FS_READ_ONLY);
                if let Some(root) = parent.parent() {
                    for name in ["lib", "lib64"] {
                        let runtime = root.join(name);
                        if runtime.is_dir() {
                            paths.insert(runtime, FS_READ_ONLY);
                        }
                    }
                }
            }
        }
        let targets = paths.keys().cloned().collect::<Vec<_>>();
        for target in targets {
            for ancestor in target.ancestors().skip(1) {
                paths.entry(ancestor.to_path_buf()).or_insert(FS_TRAVERSE);
            }
        }
        Self::from_paths(paths)
    }

    fn from_paths(paths: BTreeMap<PathBuf, u64>) -> DomainResult<Arc<Self>> {
        let mut rules = Vec::new();
        for (path, access) in paths {
            match open_path(&path) {
                Ok(fd) => rules.push(PathRule { access, fd }),
                Err(error) => {
                    for rule in rules {
                        // SAFETY: these descriptors were opened above and are owned by this builder.
                        unsafe { libc::close(rule.fd) };
                    }
                    return Err(DomainError::new(
                        ErrorCode::PolicyDenied,
                        format!("sandbox path cannot be opened: {error}"),
                    ));
                }
            }
        }
        Ok(Arc::new(Self { rules }))
    }

    pub fn apply(&self) -> std::io::Result<()> {
        let attr = RulesetAttr {
            handled_access_fs: FS_STAGING | FS_RUNTIME,
        };
        // SAFETY: attr is a valid landlock_ruleset_attr for the duration of this syscall.
        let ruleset = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &attr as *const RulesetAttr,
                std::mem::size_of::<RulesetAttr>(),
                0,
            )
        };
        if ruleset < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let ruleset = ruleset as libc::c_int;
        for rule in &self.rules {
            let path = PathBeneathAttr {
                allowed_access: rule.access,
                parent_fd: rule.fd,
            };
            // SAFETY: path and its parent descriptor remain valid for this syscall.
            let result = unsafe {
                libc::syscall(
                    libc::SYS_landlock_add_rule,
                    ruleset,
                    LANDLOCK_RULE_PATH_BENEATH,
                    &path as *const PathBeneathAttr,
                    0,
                )
            };
            if result < 0 {
                // SAFETY: ruleset is owned by this child and can be closed on this error path.
                unsafe { libc::close(ruleset) };
                return Err(std::io::Error::last_os_error());
            }
        }
        // SAFETY: these prctl/syscall operations affect only the forked child.
        if unsafe { libc::prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } < 0 {
            // SAFETY: ruleset is owned by this child.
            unsafe { libc::close(ruleset) };
            return Err(std::io::Error::last_os_error());
        }
        deny_network()?;
        // SAFETY: ruleset is a valid descriptor, and no_new_privs was set successfully.
        if unsafe { libc::syscall(libc::SYS_landlock_restrict_self, ruleset, 0) } < 0 {
            // SAFETY: ruleset is owned by this child.
            unsafe { libc::close(ruleset) };
            return Err(std::io::Error::last_os_error());
        }
        // Do not leak storage or other inherited descriptors into the untrusted process.
        for fd in 3..4096 {
            // SAFETY: closing an already closed descriptor is harmless on this cleanup path.
            unsafe { libc::close(fd) };
        }
        Ok(())
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        for rule in &self.rules {
            // SAFETY: each rule owns one descriptor; repeated closes on the child post-cleanup
            // path are harmless and do not affect the parent process.
            unsafe { libc::close(rule.fd) };
        }
    }
}

fn open_path(path: &Path) -> std::io::Result<libc::c_int> {
    use std::os::unix::ffi::OsStrExt;

    let path = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "path contains NUL"))?;
    // SAFETY: path is NUL-terminated and no flags require a writable object.
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
    if fd < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(fd)
    }
}

pub(crate) fn deny_network() -> std::io::Result<()> {
    let mut instructions = [
        // SAFETY: these constructors only build a fixed in-memory BPF instruction array.
        unsafe { libc::BPF_STMT(BPF_LD | BPF_W | BPF_ABS, 0) },
        // SAFETY: fixed instruction constructor.
        unsafe { libc::BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, libc::SYS_socket as u32, 0, 1) },
        // SAFETY: fixed instruction constructor.
        unsafe {
            libc::BPF_STMT(
                BPF_RET | BPF_K,
                SECCOMP_RET_ERRNO | (libc::EPERM as u32 & 0x0000_ffff),
            )
        },
        // SAFETY: fixed instruction constructor.
        unsafe { libc::BPF_STMT(BPF_RET | BPF_K, libc::SECCOMP_RET_ALLOW) },
    ];
    let mut program = libc::sock_fprog {
        len: instructions.len() as u16,
        filter: instructions.as_mut_ptr(),
    };
    // SAFETY: program and instructions remain valid for this prctl call in the forked child.
    if unsafe {
        libc::prctl(
            PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER,
            &mut program as *mut libc::sock_fprog,
        )
    } < 0
    {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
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

fn is_prefix(prefix: &[String], path: &[String]) -> bool {
    prefix.len() <= path.len() && prefix.iter().zip(path).all(|(left, right)| left == right)
}

fn policy_denied(message: &str) -> DomainError {
    DomainError::new(ErrorCode::PolicyDenied, message)
}
