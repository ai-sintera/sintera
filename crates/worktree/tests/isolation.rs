use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sintera_domain::ErrorCode;
use sintera_worktree::{WorktreeManager, resolve_head};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    repository: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sintera-worktree-test-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        let repository = root.join("repository");
        fs::create_dir_all(&repository).unwrap();
        git(&repository, &["init", "--quiet"]);
        git(&repository, &["config", "user.name", "Fixture"]);
        git(
            &repository,
            &["config", "user.email", "fixture@example.invalid"],
        );
        fs::write(repository.join("README.md"), "base\n").unwrap();
        git(&repository, &["add", "README.md"]);
        git(&repository, &["commit", "--quiet", "-m", "base"]);
        Self { root, repository }
    }

    fn manager(&self) -> WorktreeManager {
        WorktreeManager::new(&self.repository, self.repository.join(".sintera/worktrees")).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn git(repository: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .args(arguments)
        .current_dir(repository)
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .status()
        .unwrap();
    assert!(status.success(), "git {arguments:?} failed");
}

#[test]
fn detached_worktree_write_commit_patch_and_cleanup_stay_contained() {
    let fixture = Fixture::new();
    let base = resolve_head(&fixture.repository).unwrap();
    let manager = fixture.manager();
    let assigned = manager.path_for("run-1").unwrap();
    let worktree = manager.create("run-1", &base).unwrap();

    assert_eq!(assigned, worktree.path());
    assert!(worktree.path().starts_with(manager.root()));
    assert_eq!(worktree.head_revision().unwrap(), base);

    worktree
        .write(Path::new("nested/FIXTURE.md"), "fixture change\n")
        .unwrap();
    let candidate = worktree
        .commit(&[PathBuf::from("nested/FIXTURE.md")], "T020 fixture")
        .unwrap();
    assert_eq!(candidate.len(), 40);
    assert_ne!(candidate, base);
    assert_eq!(worktree.head_revision().unwrap(), candidate);
    assert!(!fixture.repository.join("nested/FIXTURE.md").exists());
    assert!(
        worktree
            .patch_from_base()
            .unwrap()
            .contains("fixture change")
    );

    worktree.cleanup().unwrap();
    assert!(!assigned.exists());
}

#[test]
fn absolute_parent_and_symlink_writes_are_denied_without_escape() {
    let fixture = Fixture::new();
    let base = resolve_head(&fixture.repository).unwrap();
    let manager = fixture.manager();
    let worktree = manager.create("run-safe", &base).unwrap();
    let outside = fixture.root.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("existing"), "unchanged").unwrap();

    for path in [PathBuf::from("../escape"), PathBuf::from("/tmp/escape")] {
        let error = worktree.write(&path, "denied").unwrap_err();
        assert_eq!(error.code(), ErrorCode::PolicyDenied);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&outside, worktree.path().join("linked")).unwrap();
        symlink(
            outside.join("existing"),
            worktree.path().join("existing-link"),
        )
        .unwrap();
        for path in [
            PathBuf::from("linked/escape"),
            PathBuf::from("existing-link"),
        ] {
            let error = worktree.write(&path, "denied").unwrap_err();
            assert_eq!(error.code(), ErrorCode::PolicyDenied);
        }
    }

    assert_eq!(
        fs::read_to_string(outside.join("existing")).unwrap(),
        "unchanged"
    );
    assert!(!outside.join("escape").exists());
    assert!(!fixture.root.join("escape").exists());
}

#[test]
fn invalid_run_identity_and_mismatched_base_fail_before_worktree_creation() {
    let fixture = Fixture::new();
    let manager = fixture.manager();
    for run_id in ["../escape", "contains/slash", ""] {
        assert_eq!(
            manager.path_for(run_id).unwrap_err().code(),
            ErrorCode::ContractValidationFailed
        );
    }
    let error = manager
        .create("run-bad-base", "not-a-revision")
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);
    assert!(!manager.root().join("run-bad-base").exists());
}

#[test]
fn git_metadata_redirection_is_denied_before_write_or_commit() {
    let fixture = Fixture::new();
    let base = resolve_head(&fixture.repository).unwrap();
    let worktree = fixture.manager().create("run-git-metadata", &base).unwrap();
    let gitfile = worktree.path().join(".git");
    let original = fs::read_to_string(&gitfile).unwrap();
    let redirection = format!("gitdir: {}\n", fixture.repository.join(".git").display());

    let error = worktree.write(".git", &redirection).unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert_eq!(fs::read_to_string(&gitfile).unwrap(), original);
    let error = worktree
        .commit(&[PathBuf::from(".git")], "must not mutate git metadata")
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
}

#[cfg(unix)]
#[test]
fn symlinked_worktree_root_is_denied_before_outside_creation() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let outside = fixture.root.join("outside-root");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, fixture.repository.join(".sintera")).unwrap();
    let error = WorktreeManager::new(
        &fixture.repository,
        fixture.repository.join(".sintera/worktrees"),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(!outside.join("worktrees").exists());
}
