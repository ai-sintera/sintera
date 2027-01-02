mod common;

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;
use sintera_tools::{CancellationToken, ToolResultStatus};

use common::{Fixture, call, policy};

#[test]
fn native_tools_complete_an_iterative_coding_loop_without_mcp() {
    let fixture = Fixture::new();
    let (gateway, audit) = fixture.gateway(policy());
    let base = fixture.base.clone();

    let listed = gateway
        .dispatch(call("list", json!({"path": ".", "max_entries": 16})), None)
        .unwrap();
    assert_eq!(listed.status, ToolResultStatus::Succeeded);
    assert!(listed.data["entries"].as_array().unwrap().len() >= 2);

    let read = gateway
        .dispatch(call("read", json!({"path": "src/lib.txt"})), None)
        .unwrap();
    assert!(read.data["content"].as_str().unwrap().contains("alpha"));

    let written = gateway
        .dispatch(
            call(
                "write",
                json!({"path": "src/lib.txt", "content": "beta\nneedle one\nneedle two\n"}),
            ),
            None,
        )
        .unwrap();
    assert_eq!(written.status, ToolResultStatus::Succeeded);
    assert_eq!(written.artifacts.len(), 1);

    let patched = gateway
        .dispatch(
            call(
                "patch",
                json!({"path": "src/lib.txt", "old_string": "beta", "new_string": "gamma"}),
            ),
            None,
        )
        .unwrap();
    assert_eq!(patched.status, ToolResultStatus::Succeeded);

    let searched = gateway
        .dispatch(
            call(
                "search",
                json!({"path": "src", "pattern": "needle", "max_results": 1}),
            ),
            None,
        )
        .unwrap();
    assert_eq!(searched.data["matches"].as_array().unwrap().len(), 1);
    assert_eq!(searched.data["truncated"], true);

    let inspected = gateway
        .dispatch(
            call(
                "git_inspect",
                json!({"operation": "status", "max_entries": 16}),
            ),
            None,
        )
        .unwrap();
    assert_eq!(inspected.status, ToolResultStatus::Succeeded);
    assert!(
        inspected.data["stdout"]
            .as_str()
            .unwrap()
            .contains("src/lib.txt")
    );

    let diff = gateway
        .dispatch(
            call(
                "git_diff",
                json!({"base_revision": base, "path": "src/lib.txt"}),
            ),
            None,
        )
        .unwrap();
    assert_eq!(diff.status, ToolResultStatus::Succeeded);
    assert!(diff.data["diff"].as_str().unwrap().contains("gamma"));
    assert!(
        fs::read_to_string(fixture.worktree.path().join("src/lib.txt"))
            .unwrap()
            .starts_with("gamma")
    );
    assert_eq!(
        audit
            .events()
            .iter()
            .filter(|event| event.event_type == "tool.call.completed")
            .count(),
        7
    );
}

#[test]
fn traversal_absolute_git_credential_and_unsafe_paths_are_denied() {
    let fixture = Fixture::new();
    let (gateway, _) = fixture.gateway(policy());
    let outside = fixture.outside();
    let original = fs::read_to_string(&outside).unwrap();
    for path in [
        "../escape",
        "/tmp/escape",
        "src/../../escape",
        ".git/config",
        ".env",
        "src/.env.local",
        "credentials.json",
        "src\\escape",
        "src/\ninvalid",
        "src/./file",
    ] {
        let result = gateway
            .dispatch(
                call("write", json!({"path": path, "content": "must-not-write"})),
                None,
            )
            .unwrap();
        assert_eq!(result.status, ToolResultStatus::Denied, "path: {path:?}");
        assert!(matches!(
            result.policy_decision.reason_code.as_str(),
            "path_escape" | "unsafe_filename" | "credential_path" | "git_metadata_denied"
        ));
    }
    assert_eq!(fs::read_to_string(outside).unwrap(), original);
    assert!(!fixture.root.join("escape").exists());
}

#[cfg(unix)]
#[test]
fn symlink_hard_link_and_check_use_races_never_modify_outside_files() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let (gateway, _) = fixture.gateway(policy());
    let outside = fixture.outside();
    let original = fs::read_to_string(&outside).unwrap();
    symlink(&outside, fixture.worktree.path().join("src/link.txt")).unwrap();
    symlink(&outside, fixture.worktree.path().join("src/link-dir")).unwrap();
    for path in ["src/link.txt", "src/link-dir/escape"] {
        let result = gateway
            .dispatch(
                call("write", json!({"path": path, "content": "must-not-write"})),
                None,
            )
            .unwrap();
        assert_eq!(result.status, ToolResultStatus::Denied);
        assert_eq!(result.policy_decision.reason_code, "link_escape");
    }
    fs::hard_link(&outside, fixture.worktree.path().join("src/hard.txt")).unwrap();
    for tool in ["read", "write"] {
        let arguments = if tool == "read" {
            json!({"path": "src/hard.txt"})
        } else {
            json!({"path": "src/hard.txt", "content": "must-not-write"})
        };
        let result = gateway.dispatch(call(tool, arguments), None).unwrap();
        assert_eq!(result.status, ToolResultStatus::Denied);
        assert_eq!(result.policy_decision.reason_code, "hard_link");
    }

    let race_path = fixture.worktree.path().join("src/race.txt");
    fs::write(&race_path, "inside\n").unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let attacker = {
        let stop = Arc::clone(&stop);
        let race_path = race_path.clone();
        let outside = outside.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let _ = fs::remove_file(&race_path);
                let _ = symlink(&outside, &race_path);
                std::thread::yield_now();
                let _ = fs::remove_file(&race_path);
                let _ = fs::write(&race_path, "inside\n");
                std::thread::yield_now();
                let _ = fs::remove_file(&race_path);
                let _ = fs::hard_link(&outside, &race_path);
            }
        })
    };
    for _ in 0..32 {
        let _ = gateway.dispatch(
            call(
                "write",
                json!({"path": "src/race.txt", "content": "inside-update\n"}),
            ),
            None,
        );
    }
    stop.store(true, Ordering::Relaxed);
    attacker.join().unwrap();
    assert_eq!(fs::read_to_string(outside).unwrap(), original);
}

#[test]
fn large_directory_list_is_bounded_during_traversal() {
    let fixture = Fixture::new();
    let directory = fixture.worktree.path().join("src/many");
    fs::create_dir(&directory).unwrap();
    for index in 0..128 {
        fs::write(directory.join(format!("entry-{index:03}.txt")), "x").unwrap();
    }
    let (gateway, _) = fixture.gateway(policy());
    let started = std::time::Instant::now();
    let result = gateway
        .dispatch(
            call("list", json!({"path": "src/many", "max_entries": 2})),
            None,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Succeeded);
    assert_eq!(result.data["entries"].as_array().unwrap().len(), 2);
    assert_eq!(result.data["truncated"], true);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn oversized_output_cancellation_and_root_substitution_are_bounded() {
    let fixture = Fixture::new();
    let mut bounded = policy();
    bounded.limits.max_file_bytes = 64;
    bounded.limits.max_tool_output_bytes = 128;
    let bounded = bounded.seal().unwrap();
    fs::write(
        fixture.worktree.path().join("src/large.txt"),
        "x".repeat(2048),
    )
    .unwrap();
    let (gateway, _) = fixture.gateway(bounded);
    let result = gateway
        .dispatch(call("read", json!({"path": "src/large.txt"})), None)
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Failed);
    assert_eq!(result.data["reason_code"], "output_limit_exceeded");
    assert!(serde_json::to_vec(&result).unwrap().len() < 4096);

    fs::write(
        fixture.worktree.path().join("src/binary.txt"),
        [0xff, 0xfe, 0x80],
    )
    .unwrap();
    let result = gateway
        .dispatch(call("read", json!({"path": "src/binary.txt"})), None)
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Failed);
    assert_eq!(result.data["reason_code"], "non_utf8_content");
    assert!(serde_json::to_vec(&result).unwrap().len() < 4096);

    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let result = gateway
        .dispatch_cancellable(
            call(
                "write",
                json!({"path": "src/cancelled.txt", "content": "no"}),
            ),
            None,
            &cancelled,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Cancelled);
    assert!(!fixture.worktree.path().join("src/cancelled.txt").exists());
}

#[test]
fn replacing_the_assigned_worktree_fails_closed() {
    let fixture = Fixture::new();
    let (gateway, _) = fixture.gateway(policy());
    let original = fixture.worktree.path().to_path_buf();
    let moved = original.with_file_name("retired-worktree");
    fs::rename(&original, moved).unwrap();
    fs::create_dir(&original).unwrap();
    let result = gateway
        .dispatch(call("read", json!({"path": "README.md"})), None)
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Denied);
    assert_eq!(result.policy_decision.reason_code, "worktree_changed");
}
