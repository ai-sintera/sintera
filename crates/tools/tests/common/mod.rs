#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_domain::{
    ApprovalPolicy, CommandPolicy, ExecutionPolicy, FilesystemPolicy, NetworkDefault,
    NetworkPolicy, ResourceLimits, RetentionPolicy,
};
use sintera_tools::{MemoryAudit, ToolCall, ToolGateway};
use sintera_worktree::{Worktree, WorktreeManager, resolve_head};

pub const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
pub static ENVIRONMENT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static NEXT_CALL: AtomicU64 = AtomicU64::new(1);
static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

pub struct Fixture {
    pub root: PathBuf,
    pub repository: PathBuf,
    pub worktree: Worktree,
    pub base: String,
}

impl Fixture {
    pub fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sintera-native-tools-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        let repository = root.join("repository");
        fs::create_dir_all(repository.join("src")).unwrap();
        git(&repository, &["init", "--quiet"]);
        git(&repository, &["config", "user.name", "Fixture"]);
        git(
            &repository,
            &["config", "user.email", "fixture@example.invalid"],
        );
        fs::write(repository.join("README.md"), "base readme\n").unwrap();
        fs::write(
            repository.join("src/lib.txt"),
            "alpha\nneedle base\nomega\n",
        )
        .unwrap();
        git(&repository, &["add", "README.md", "src/lib.txt"]);
        git(&repository, &["commit", "--quiet", "-m", "base"]);
        let base = resolve_head(&repository).unwrap();
        let worktree = WorktreeManager::new(&repository, repository.join(".sintera/worktrees"))
            .unwrap()
            .create("run-1", &base)
            .unwrap();
        Self {
            root,
            repository,
            worktree,
            base,
        }
    }

    pub fn gateway(&self, policy: ExecutionPolicy) -> (ToolGateway, Arc<MemoryAudit>) {
        let audit = Arc::new(MemoryAudit::new());
        let gateway = ToolGateway::new(self.worktree.clone(), policy, audit.clone()).unwrap();
        (gateway, audit)
    }

    pub fn outside(&self) -> PathBuf {
        let path = self.root.join("outside.txt");
        if !path.exists() {
            fs::write(&path, "outside-unchanged\n").unwrap();
        }
        path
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

pub fn policy() -> ExecutionPolicy {
    ExecutionPolicy {
        schema_version: "1.0".into(),
        id: "native-tools-test".into(),
        version: "1.0.0".into(),
        filesystem: FilesystemPolicy {
            read_roots: vec![".".into()],
            write_roots: vec![".".into()],
            denied_names: vec![".git".into(), ".env".into(), "credentials.json".into()],
        },
        commands: vec![],
        network: NetworkPolicy {
            default: NetworkDefault::Deny,
            provider_origins: vec!["https://api.openai.com".into()],
            allow_tools: false,
            allow_evaluators: false,
        },
        approvals: ApprovalPolicy {
            required_for: vec![],
            max_lifetime_seconds: 300,
        },
        limits: ResourceLimits {
            max_file_bytes: 1024 * 1024,
            max_tool_output_bytes: 64 * 1024,
            max_tool_calls: 128,
            max_command_seconds: 2,
        },
        retention: RetentionPolicy {
            preserve_candidates: true,
            preserve_evidence: true,
            disposable_worktree: true,
        },
        content_hash: String::new(),
    }
    .seal()
    .unwrap()
}

pub fn command_policy(id: &str, mode: &str, timeout: u64, output: u64) -> CommandPolicy {
    let executable = std::env::current_exe().unwrap();
    let executable_sha256 = hex(Sha256::digest(fs::read(&executable).unwrap()));
    let mut environment = BTreeMap::new();
    environment.insert("SINTERA_TOOL_FIXTURE_MODE".into(), mode.into());
    environment.insert("SINTERA_FIXTURE_ALLOWED".into(), "visible".into());
    CommandPolicy {
        id: id.into(),
        executable: executable.to_string_lossy().into_owned(),
        executable_sha256,
        fixed_arguments: vec![
            "--exact".into(),
            "common::native_command_fixture".into(),
            "--nocapture".into(),
        ],
        argument_schema: json!({"type": "object", "additionalProperties": false}),
        environment,
        timeout_seconds: timeout,
        max_output_bytes: output,
    }
}

pub fn sealed_policy_with_command(command: CommandPolicy) -> ExecutionPolicy {
    let mut policy = policy();
    policy.limits.max_command_seconds = command.timeout_seconds.max(1);
    policy.commands = vec![command];
    policy.seal().unwrap()
}

pub fn call(tool_name: &str, arguments: Value) -> ToolCall {
    let sequence = NEXT_CALL.fetch_add(1, Ordering::Relaxed);
    ToolCall {
        schema_version: "1.0".into(),
        call_id: format!("call-{sequence}"),
        run_id: "run-1".into(),
        task_id: "task-worker".into(),
        session_id: "session-worker".into(),
        generation: 1,
        round: sequence,
        candidate_revision: None,
        tool_name: tool_name.into(),
        tool_contract_version: "1.0".into(),
        arguments,
        idempotency_key: format!("run-1:call-{sequence}"),
        request_hash: String::new(),
    }
    .seal()
    .unwrap()
}

pub fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn native_command_fixture() {
    let Ok(mode) = std::env::var("SINTERA_TOOL_FIXTURE_MODE") else {
        return;
    };
    match mode.as_str() {
        "env" => {
            let leaked = std::env::var_os("SINTERA_PROVIDER_TEST_CANARY").is_some();
            println!("provider_canary={leaked}");
            println!(
                "allowed={}",
                std::env::var("SINTERA_FIXTURE_ALLOWED").unwrap_or_default()
            );
            assert!(
                !leaked,
                "provider credential canary entered the tool environment"
            );
        }
        "flood" => {
            let chunk = [b'x'; 8192];
            for _ in 0..256 {
                if std::io::stdout().write_all(&chunk).is_err() {
                    break;
                }
            }
        }
        "non-utf8" => {
            std::io::stdout()
                .write_all(&[0xff, 0xfe, 0xfd, 0x80])
                .unwrap();
        }
        "sleep" => std::thread::sleep(Duration::from_secs(60)),
        "tree" | "orphan" => {
            let mut child = Command::new(std::env::current_exe().unwrap());
            child.args(["--exact", "common::native_command_fixture", "--nocapture"]);
            child.env("SINTERA_TOOL_FIXTURE_MODE", "sleep");
            // The fixture deliberately leaves reaping to the supervising Tool Gateway process group.
            #[allow(clippy::zombie_processes)]
            let child = child.spawn().unwrap();
            fs::write(
                std::env::var_os("SINTERA_FIXTURE_PID_FILE").unwrap(),
                child.id().to_string(),
            )
            .unwrap();
            if mode == "tree" {
                std::thread::sleep(Duration::from_secs(60));
            }
        }
        "network" => {
            if TcpListener::bind("127.0.0.1:0").is_ok() {
                println!("network-allowed");
                std::process::exit(9);
            }
            println!("network-denied");
        }
        "read-outside" => {
            if fs::read(std::env::var_os("SINTERA_FIXTURE_OUTSIDE").unwrap()).is_ok() {
                println!("outside-read");
                std::process::exit(9);
            }
            println!("outside-denied");
        }
        "write-outside" => {
            if fs::write(
                std::env::var_os("SINTERA_FIXTURE_OUTSIDE").unwrap(),
                "must-not-write",
            )
            .is_ok()
            {
                println!("outside-written");
                std::process::exit(9);
            }
            println!("outside-denied");
        }
        _ => panic!("unknown fixture mode"),
    }
}
