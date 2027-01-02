//! Canonical isolated Git worktree lifecycle for Sintera local execution.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use sintera_domain::{DomainError, DomainResult, ErrorCode};

#[derive(Debug, Clone)]
pub struct WorktreeManager {
    repository: PathBuf,
    root: PathBuf,
}

impl WorktreeManager {
    pub fn new(repository: impl AsRef<Path>, root: impl AsRef<Path>) -> DomainResult<Self> {
        let repository = canonical_directory(repository.as_ref(), "repository")?;
        if repository.to_str().is_none() {
            return Err(DomainError::validation(
                "repository path must be valid UTF-8 for run.v1",
            ));
        }
        let root = create_contained_directory(&repository, root, "worktree root")?;
        Ok(Self { repository, root })
    }

    pub fn in_repository(repository: impl AsRef<Path>) -> DomainResult<Self> {
        let repository = repository.as_ref();
        Self::new(repository, repository.join(".sintera/worktrees"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn repository(&self) -> &Path {
        &self.repository
    }

    pub fn path_for(&self, run_id: &str) -> DomainResult<PathBuf> {
        validate_run_id(run_id)?;
        Ok(self.root.join(run_id))
    }

    pub fn create(&self, run_id: &str, base_revision: &str) -> DomainResult<Worktree> {
        validate_revision(base_revision, "base_revision")?;
        let path = self.path_for(run_id)?;
        if path.exists() || fs::symlink_metadata(&path).is_ok() {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "assigned worktree path already exists",
            ));
        }
        let path_text = utf8_path(&path)?;
        git(
            &self.repository,
            &["worktree", "add", "--detach", path_text, base_revision],
        )?;
        let canonical = canonical_directory(&path, "assigned worktree")?;
        if !canonical.starts_with(&self.root) {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "created worktree escaped its canonical root",
            ));
        }
        let worktree = Worktree {
            repository: self.repository.clone(),
            root: self.root.clone(),
            path: canonical,
            base_revision: base_revision.to_owned(),
        };
        if worktree.head_revision()? != base_revision {
            return Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "worktree HEAD does not match the admitted base revision",
            ));
        }
        Ok(worktree)
    }
}

#[derive(Debug, Clone)]
pub struct Worktree {
    repository: PathBuf,
    root: PathBuf,
    path: PathBuf,
    base_revision: String,
}

impl Worktree {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn base_revision(&self) -> &str {
        &self.base_revision
    }

    pub fn write(&self, relative: impl AsRef<Path>, content: &str) -> DomainResult<()> {
        let relative = validated_relative(relative.as_ref())?;
        let path = self.path.join(&relative);
        let parent = path
            .parent()
            .ok_or_else(|| DomainError::new(ErrorCode::PolicyDenied, "write path has no parent"))?;
        ensure_canonical_parent(&self.path, parent)?;
        if let Ok(metadata) = fs::symlink_metadata(&path)
            && (metadata.file_type().is_symlink() || !metadata.is_file())
        {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "write target must be a regular non-symlink file",
            ));
        }

        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            options.custom_flags(libc::O_NOFOLLOW).mode(0o600);
        }
        let mut file = options.open(&path).map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "unable to open the guarded worktree write target",
            )
        })?;
        file.write_all(content.as_bytes()).map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "unable to finish the guarded worktree write",
            )
        })
    }

    pub fn commit(&self, paths: &[PathBuf], message: &str) -> DomainResult<String> {
        if paths.is_empty() || message.trim().is_empty() {
            return Err(DomainError::validation(
                "candidate commit requires paths and a nonempty message",
            ));
        }
        let mut relative_add = vec!["add".to_owned(), "--".to_owned()];
        for path in paths {
            relative_add.push(validated_relative(path)?.to_str().unwrap().to_owned());
        }
        let references: Vec<&str> = relative_add.iter().map(String::as_str).collect();
        git(&self.path, &references)?;
        git(
            &self.path,
            &["commit", "--quiet", "--no-verify", "-m", message],
        )?;
        self.head_revision()
    }

    pub fn head_revision(&self) -> DomainResult<String> {
        let output = git(&self.path, &["rev-parse", "HEAD"])?;
        let revision = String::from_utf8(output.stdout).map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "git returned a non-UTF-8 revision",
            )
        })?;
        let revision = revision.trim();
        validate_revision(revision, "candidate_revision")?;
        Ok(revision.to_owned())
    }

    /// Canonical metadata directories for read-only native Git inspection. Both paths must remain
    /// inside the originating repository's real `.git` directory; arbitrary gitfile redirection fails.
    pub fn git_metadata_paths(&self) -> DomainResult<(PathBuf, PathBuf)> {
        let control = self.path.join(".git");
        let metadata = fs::symlink_metadata(&control).map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "worktree Git control file is unavailable",
            )
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > 4096 {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "worktree Git control path must be a bounded regular file",
            ));
        }
        let control = fs::read_to_string(&control).map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "worktree Git control file is unreadable",
            )
        })?;
        let mut lines = control.lines();
        let target = lines
            .next()
            .and_then(|line| line.strip_prefix("gitdir: "))
            .filter(|target| !target.is_empty())
            .ok_or_else(|| {
                DomainError::new(
                    ErrorCode::PolicyDenied,
                    "worktree Git control file is malformed",
                )
            })?;
        if lines.next().is_some() {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "worktree Git control file contains ambiguous redirection",
            ));
        }
        let target = PathBuf::from(target);
        let target = if target.is_absolute() {
            target
        } else {
            self.path.join(target)
        };
        let repository_git = self.repository.join(".git").canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "repository Git metadata is unavailable",
            )
        })?;
        let git_dir = target.canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "worktree Git directory is unavailable",
            )
        })?;
        let common_source = git_dir.join("commondir");
        let common_dir = if common_source.exists() {
            let common = fs::read_to_string(common_source).map_err(|_| {
                DomainError::new(
                    ErrorCode::PolicyDenied,
                    "worktree common directory is unreadable",
                )
            })?;
            let mut lines = common.lines();
            let common = lines
                .next()
                .filter(|line| !line.is_empty())
                .ok_or_else(|| {
                    DomainError::new(
                        ErrorCode::PolicyDenied,
                        "worktree common directory is malformed",
                    )
                })?;
            if lines.next().is_some() {
                return Err(DomainError::new(
                    ErrorCode::PolicyDenied,
                    "worktree common directory is ambiguous",
                ));
            }
            let common = PathBuf::from(common);
            if common.is_absolute() {
                common
            } else {
                git_dir.join(common)
            }
        } else {
            git_dir.clone()
        };
        let common_dir = common_dir.canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "worktree common Git directory is unavailable",
            )
        })?;
        if !git_dir.is_dir()
            || !common_dir.is_dir()
            || !git_dir.starts_with(&repository_git)
            || !common_dir.starts_with(&repository_git)
        {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "worktree Git metadata escaped its originating repository",
            ));
        }
        Ok((git_dir, common_dir))
    }

    pub fn patch_from_base(&self) -> DomainResult<String> {
        let output = git(
            &self.path,
            &[
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                &self.base_revision,
                "HEAD",
                "--",
            ],
        )?;
        String::from_utf8(output.stdout).map_err(|_| {
            DomainError::new(
                ErrorCode::ContractValidationFailed,
                "T020 supports UTF-8 text patches only",
            )
        })
    }

    pub fn cleanup(&self) -> DomainResult<()> {
        let canonical = canonical_directory(&self.path, "assigned worktree")?;
        if !canonical.starts_with(&self.root) || canonical == self.root {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "refusing to clean a path outside the assigned worktree root",
            ));
        }
        git(
            &self.repository,
            &["worktree", "remove", "--force", utf8_path(&canonical)?],
        )?;
        Ok(())
    }
}

pub fn resolve_head(repository: impl AsRef<Path>) -> DomainResult<String> {
    let repository = canonical_directory(repository.as_ref(), "repository")?;
    let output = git(&repository, &["rev-parse", "HEAD"])?;
    let revision = String::from_utf8(output.stdout).map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "git returned a non-UTF-8 revision",
        )
    })?;
    let revision = revision.trim();
    validate_revision(revision, "base_revision")?;
    Ok(revision.to_owned())
}

pub fn create_contained_directory(
    repository: impl AsRef<Path>,
    path: impl AsRef<Path>,
    field: &str,
) -> DomainResult<PathBuf> {
    let repository = canonical_directory(repository.as_ref(), "repository")?;
    let path = path.as_ref();
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        repository.join(path)
    };
    let relative = candidate.strip_prefix(&repository).map_err(|_| {
        DomainError::new(
            ErrorCode::PolicyDenied,
            format!("{field} must remain inside the canonical repository"),
        )
    })?;
    if relative.as_os_str().is_empty() {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            format!("{field} must be a repository subdirectory"),
        ));
    }

    let mut current = repository.clone();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                format!("{field} contains a non-normal component"),
            ));
        };
        if name
            .to_str()
            .is_none_or(|name| name.eq_ignore_ascii_case(".git"))
        {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                format!("{field} cannot enter Git metadata or a non-UTF-8 path"),
            ));
        }
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(DomainError::new(
                    ErrorCode::PolicyDenied,
                    format!("{field} must contain only real directories"),
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current).map_err(|_| {
                    DomainError::new(
                        ErrorCode::ExecutionFailed,
                        format!("unable to create a guarded {field} component"),
                    )
                })?;
            }
            Err(_) => {
                return Err(DomainError::new(
                    ErrorCode::PolicyDenied,
                    format!("{field} metadata cannot be inspected safely"),
                ));
            }
        }
        let canonical = current.canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                format!("{field} cannot be canonicalized"),
            )
        })?;
        if !canonical.starts_with(&repository) {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                format!("{field} escaped the canonical repository"),
            ));
        }
    }
    Ok(current)
}

fn git(directory: &Path, arguments: &[&str]) -> DomainResult<Output> {
    let mut command = Command::new("git");
    command
        .arg("-c")
        .arg("core.hooksPath=/dev/null")
        .arg("-c")
        .arg("commit.gpgsign=false")
        .arg("-c")
        .arg("user.name=Sintera")
        .arg("-c")
        .arg("user.email=sintera@localhost")
        .args(arguments)
        .current_dir(directory)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "/bin/false")
        .env("SSH_ASKPASS", "/bin/false")
        .env("GIT_SSH_COMMAND", "/bin/false")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("LC_ALL", "C");
    let output = command
        .output()
        .map_err(|_| DomainError::new(ErrorCode::ExecutionFailed, "unable to execute local git"))?;
    if !output.status.success() {
        return Err(DomainError::new(
            ErrorCode::ExecutionFailed,
            "local git command failed without exposing its output",
        ));
    }
    Ok(output)
}

fn canonical_directory(path: &Path, field: &str) -> DomainResult<PathBuf> {
    let canonical = path.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            format!("{field} does not exist or cannot be canonicalized"),
        )
    })?;
    if !canonical.is_dir() {
        return Err(DomainError::validation(format!(
            "{field} must be a directory"
        )));
    }
    Ok(canonical)
}

fn utf8_path(path: &Path) -> DomainResult<&str> {
    path.to_str()
        .ok_or_else(|| DomainError::validation("execution paths must be valid UTF-8"))
}

fn validate_run_id(value: &str) -> DomainResult<()> {
    let mut chars = value.chars();
    let valid_first = chars
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit());
    if !valid_first
        || value.len() > 128
        || !chars.all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
    {
        return Err(DomainError::validation(
            "run identity must match [a-z0-9][a-z0-9-]* and be at most 128 bytes",
        ));
    }
    Ok(())
}

fn validate_revision(value: &str, field: &str) -> DomainResult<()> {
    if value.len() != 40
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(DomainError::validation(format!(
            "{field} must contain 40 lowercase hexadecimal characters"
        )));
    }
    Ok(())
}

fn validated_relative(path: &Path) -> DomainResult<PathBuf> {
    if path.as_os_str().is_empty() || path.is_absolute() || path.components().count() > 32 {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            "write path must be a bounded relative path",
        ));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(value) if !value.is_empty() => {
                if value
                    .to_str()
                    .is_none_or(|value| value.eq_ignore_ascii_case(".git"))
                {
                    return Err(DomainError::new(
                        ErrorCode::PolicyDenied,
                        "write path cannot enter Git metadata or contain non-UTF-8 components",
                    ));
                }
                clean.push(value);
            }
            _ => {
                return Err(DomainError::new(
                    ErrorCode::PolicyDenied,
                    "write path contains an absolute, current, or parent component",
                ));
            }
        }
    }
    Ok(clean)
}

fn ensure_canonical_parent(root: &Path, parent: &Path) -> DomainResult<()> {
    let relative = parent.strip_prefix(root).map_err(|_| {
        DomainError::new(ErrorCode::PolicyDenied, "write parent escapes the worktree")
    })?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "write parent contains a non-normal component",
            ));
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(DomainError::new(
                    ErrorCode::PolicyDenied,
                    "write parent must contain only real directories",
                ));
            }
            Ok(_) => {}
            Err(_) => fs::create_dir(&current).map_err(|_| {
                DomainError::new(
                    ErrorCode::ExecutionFailed,
                    "unable to create a guarded write parent",
                )
            })?,
        }
        let canonical = current.canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "write parent cannot be canonicalized",
            )
        })?;
        if !canonical.starts_with(root) {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "write parent escaped the canonical worktree",
            ));
        }
    }
    Ok(())
}
