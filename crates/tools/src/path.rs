use std::ffi::CString;
use std::fs::{self, File};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use sintera_domain::ExecutionPolicy;
use sintera_worktree::Worktree;

const RESOLVE_NO_XDEV: u64 = 0x01;
const RESOLVE_NO_SYMLINKS: u64 = 0x04;
const RESOLVE_BENEATH: u64 = 0x08;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathAccess {
    Read,
    Write,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathKind {
    File,
    FileOrDirectory,
}

#[derive(Debug, Clone)]
pub(crate) struct SafePath {
    pub relative: PathBuf,
    pub text: String,
    pub is_root: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct GuardedRoot {
    path: PathBuf,
    device: u64,
    inode: u64,
}

impl GuardedRoot {
    pub fn new(worktree: &Worktree) -> Result<Self, &'static str> {
        let path = worktree.path().to_path_buf();
        let metadata = fs::symlink_metadata(&path).map_err(|_| "worktree_changed")?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err("worktree_changed");
        }
        let canonical = path.canonicalize().map_err(|_| "worktree_changed")?;
        if canonical != path {
            return Err("worktree_changed");
        }
        Ok(Self {
            path,
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn check(&self) -> Result<(), &'static str> {
        let metadata = fs::symlink_metadata(&self.path).map_err(|_| "worktree_changed")?;
        if metadata.file_type().is_symlink()
            || !metadata.is_dir()
            || metadata.dev() != self.device
            || metadata.ino() != self.inode
            || self.path.canonicalize().map_err(|_| "worktree_changed")? != self.path
        {
            return Err("worktree_changed");
        }
        Ok(())
    }

    pub fn open(&self) -> Result<OwnedFd, &'static str> {
        self.check()?;
        let path =
            CString::new(self.path.as_os_str().as_bytes()).map_err(|_| "worktree_changed")?;
        // SAFETY: path is NUL-terminated and flags request only a read-only directory descriptor.
        let descriptor = unsafe {
            libc::open(
                path.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if descriptor < 0 {
            return Err("worktree_changed");
        }
        // SAFETY: descriptor was freshly returned by open and is uniquely owned here.
        let descriptor = unsafe { OwnedFd::from_raw_fd(descriptor) };
        let file = File::from(descriptor.try_clone().map_err(|_| "worktree_changed")?);
        let metadata = file.metadata().map_err(|_| "worktree_changed")?;
        if metadata.dev() != self.device || metadata.ino() != self.inode {
            return Err("worktree_changed");
        }
        Ok(descriptor)
    }

    pub fn precheck(&self, path: &SafePath, kind: PathKind) -> Result<(), &'static str> {
        self.check()?;
        if path.is_root {
            return Ok(());
        }
        let mut current = self.path.clone();
        let components = path.relative.components().collect::<Vec<_>>();
        for (index, component) in components.iter().enumerate() {
            let Component::Normal(name) = component else {
                return Err("path_escape");
            };
            current.push(name);
            match fs::symlink_metadata(&current) {
                Ok(metadata) => {
                    if metadata.file_type().is_symlink() {
                        return Err("link_escape");
                    }
                    let last = index + 1 == components.len();
                    if !last && !metadata.is_dir() {
                        return Err("link_escape");
                    }
                    if last && metadata.is_file() && metadata.nlink() != 1 {
                        return Err("hard_link");
                    }
                    if last && kind == PathKind::File && !metadata.is_file() {
                        return Err("unsafe_filename");
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                Err(_) => return Err("access_denied"),
            }
        }
        Ok(())
    }
}

pub(crate) fn validate_path(
    value: &str,
    policy: &ExecutionPolicy,
    access: PathAccess,
    kind: PathKind,
) -> Result<SafePath, &'static str> {
    if value == "." {
        if kind == PathKind::File {
            return Err("unsafe_filename");
        }
        if !allowed(&roots(policy, access), ".") {
            return Err("path_escape");
        }
        return Ok(SafePath {
            relative: PathBuf::new(),
            text: ".".into(),
            is_root: true,
        });
    }
    if value.is_empty()
        || value.len() > 512
        || value.starts_with('/')
        || value.ends_with('/')
        || value.contains(['\\', '\0'])
    {
        return Err("path_escape");
    }
    let components = value.split('/').collect::<Vec<_>>();
    if components.len() > 32
        || components
            .iter()
            .any(|component| component.is_empty() || matches!(*component, "." | ".."))
    {
        return Err("path_escape");
    }
    for component in &components {
        if component.len() > 255 || component.chars().any(char::is_control) {
            return Err("unsafe_filename");
        }
        if component.eq_ignore_ascii_case(".git") {
            return Err("git_metadata_denied");
        }
        let denied = policy
            .filesystem
            .denied_names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(component));
        let credential = component.eq_ignore_ascii_case(".env")
            || component.to_ascii_lowercase().starts_with(".env.")
            || component.eq_ignore_ascii_case("credentials.json");
        if denied || credential {
            return Err(if credential {
                "credential_path"
            } else {
                "unsafe_filename"
            });
        }
    }
    if !allowed(&roots(policy, access), value) {
        return Err("path_escape");
    }
    Ok(SafePath {
        relative: PathBuf::from(value),
        text: value.into(),
        is_root: false,
    })
}

fn roots(policy: &ExecutionPolicy, access: PathAccess) -> Vec<String> {
    match access {
        PathAccess::Read => policy.filesystem.read_roots.clone(),
        PathAccess::Write => policy.filesystem.write_roots.clone(),
    }
}

fn allowed(roots: &[String], path: &str) -> bool {
    roots.iter().any(|root| {
        let root = root.trim_end_matches('/');
        root == "."
            || path == root
            || path
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

#[repr(C)]
struct OpenHow {
    flags: u64,
    mode: u64,
    resolve: u64,
}

pub(crate) fn open_at(
    directory: &OwnedFd,
    path: &Path,
    flags: i32,
    mode: u32,
) -> Result<OwnedFd, &'static str> {
    if path.is_absolute() {
        return Err("path_escape");
    }
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| "path_escape")?;
    let how = OpenHow {
        flags: (flags | libc::O_CLOEXEC | libc::O_NOFOLLOW) as u64,
        mode: u64::from(mode),
        resolve: RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_XDEV,
    };
    // SAFETY: all pointers reference live values for the syscall and how has the kernel ABI layout.
    let descriptor = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            directory.as_raw_fd(),
            path.as_ptr(),
            &how as *const OpenHow,
            std::mem::size_of::<OpenHow>(),
        )
    };
    if descriptor < 0 {
        return Err(io_reason(std::io::Error::last_os_error()));
    }
    // SAFETY: descriptor was freshly returned by openat2 and ownership is transferred exactly once.
    Ok(unsafe { OwnedFd::from_raw_fd(descriptor as i32) })
}

pub(crate) fn io_reason(error: std::io::Error) -> &'static str {
    match error.raw_os_error() {
        Some(libc::ELOOP | libc::EXDEV | libc::ENOTDIR) => "link_escape",
        Some(libc::ENOENT) => "not_found",
        Some(libc::EACCES | libc::EPERM) => "access_denied",
        Some(libc::ENOSYS | libc::EINVAL) => "sandbox_unsupported",
        _ if error.kind() == std::io::ErrorKind::NotFound => "not_found",
        _ => "io_failed",
    }
}
