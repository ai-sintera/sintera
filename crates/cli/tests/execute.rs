use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
const CANARY: &str = "sintera-cli-credential-41bf7a90";

struct Fixture {
    root: PathBuf,
    repository: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sintera-cli-test-{}-{}",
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

    fn git_output(&self, arguments: &[&str]) -> String {
        let output = Command::new("git")
            .args(arguments)
            .current_dir(&self.repository)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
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
fn execute_completes_the_fixture_and_emits_run_and_canonical_trajectories() {
    let fixture = Fixture::new();
    let brief = format!("Fix the fixture using {CANARY}");
    let output = Command::new(env!("CARGO_BIN_EXE_sintera"))
        .args(["execute", "--repository"])
        .arg(&fixture.repository)
        .args(["--brief", &brief, "--wait"])
        .env("SINTERA_SECRET_TEST", CANARY)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let run: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let fields: BTreeSet<&str> = run
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        fields,
        BTreeSet::from([
            "schema_version",
            "id",
            "brief",
            "repository_path",
            "base_revision",
            "candidate_revision",
            "worktree_path",
            "skill_version_id",
            "evaluator_version_id",
            "state",
            "concurrency_limit",
            "recovery_budget",
            "created_at",
            "finished_at",
        ])
    );
    assert_eq!(run["schema_version"], "1.0");
    assert_eq!(run["state"], "verifying");
    assert!(run["finished_at"].is_null());
    assert!(!run["brief"].as_str().unwrap().contains(CANARY));
    assert_eq!(
        run["base_revision"],
        fixture.git_output(&["rev-parse", "HEAD"]).as_str()
    );
    let run_id = run["id"].as_str().unwrap();
    let candidate = run["candidate_revision"].as_str().unwrap();
    assert_eq!(candidate.len(), 40);
    assert_eq!(fixture.git_output(&["rev-parse", candidate]), candidate);
    let candidate_file = fixture.git_output(&["show", &format!("{candidate}:FIXTURE.md")]);
    assert!(!candidate_file.contains(CANARY));
    assert!(candidate_file.contains("[REDACTED:test]"));

    let worktree = PathBuf::from(run["worktree_path"].as_str().unwrap());
    assert!(worktree.starts_with(fixture.repository.join(".sintera/worktrees")));
    let artifacts = fixture.repository.join(".sintera/artifacts").join(run_id);
    let mut trajectory_count = 0;
    for entry in fs::read_dir(&artifacts).unwrap() {
        let path = entry.unwrap().path();
        assert!(!String::from_utf8_lossy(&fs::read(&path).unwrap()).contains(CANARY));
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            let trajectory: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(trajectory["schema_version"], "1.0");
            assert_eq!(trajectory["run_id"], run_id);
            assert_eq!(trajectory["candidate_revision"], candidate);
            assert_eq!(trajectory["harness"], "structured");
            assert_eq!(trajectory["content_hash"].as_str().unwrap().len(), 64);
            assert!(!trajectory.to_string().contains(CANARY));
            trajectory_count += 1;
        }
    }
    assert_eq!(trajectory_count, 3);
    assert!(
        !String::from_utf8_lossy(
            &fs::read(fixture.repository.join(".sintera/sintera.db")).unwrap()
        )
        .contains(CANARY)
    );
    assert!(!String::from_utf8_lossy(&output.stderr).contains(CANARY));
}

#[test]
fn execute_requires_wait_and_run_completes_with_candidate_pinned_evidence() {
    let fixture = Fixture::new();
    let status = Command::new(env!("CARGO_BIN_EXE_sintera"))
        .arg("execute")
        .arg("--repository")
        .arg(&fixture.repository)
        .args(["--brief", "Fix fixture"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(2));

    let output = Command::new(env!("CARGO_BIN_EXE_sintera"))
        .arg("run")
        .arg("--repository")
        .arg(&fixture.repository)
        .args(["--brief", "Fix fixture", "--wait"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let run: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(run["state"], "completed");
    assert!(run["finished_at"].is_string());
    let candidate = run["candidate_revision"].as_str().unwrap();
    let evidence_path = fixture
        .repository
        .join(".sintera/artifacts")
        .join(run["id"].as_str().unwrap())
        .join("evidence.json");
    let evidence: serde_json::Value =
        serde_json::from_slice(&fs::read(evidence_path).unwrap()).unwrap();
    assert_eq!(evidence["schema_version"], "1.0");
    assert_eq!(evidence["candidate_revision"], candidate);
    assert_eq!(evidence["terminal_state"], "completed");
    assert!(
        evidence["checks"].as_array().unwrap().iter().all(|check| {
            check["candidate_revision"] == candidate && check["status"] == "passed"
        })
    );
    assert_eq!(evidence["review"]["candidate_revision"], candidate);
    assert_eq!(evidence["review"]["decision"], "approved");
}

#[test]
fn real_provider_without_configuration_never_falls_back_to_the_fixture() {
    let fixture = Fixture::new();
    for extra_arguments in [
        vec!["--provider", "openai"],
        vec![
            "--provider",
            "openai",
            "--config",
            "/missing/run-configuration.json",
        ],
        vec!["--provider", "deterministic"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_sintera"))
            .arg("run")
            .arg("--repository")
            .arg(&fixture.repository)
            .args(["--brief", "Real execution", "--wait"])
            .args(extra_arguments)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(3),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("provider_not_configured"));
        assert!(!fixture.repository.join(".sintera").exists());
        assert_eq!(fixture.git_output(&["status", "--porcelain"]), "");
    }
}

#[test]
fn credential_bearing_repository_path_is_not_persisted_or_logged() {
    let fixture = Fixture::new();
    let repository = fixture.root.join(CANARY);
    fs::rename(&fixture.repository, &repository).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sintera"))
        .arg("execute")
        .arg("--repository")
        .arg(&repository)
        .args(["--brief", "Fix fixture", "--wait"])
        .env("SINTERA_SECRET_TEST", CANARY)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(!String::from_utf8_lossy(&output.stdout).contains(CANARY));
    assert!(!String::from_utf8_lossy(&output.stderr).contains(CANARY));
    assert!(!repository.join(".sintera").exists());
}
