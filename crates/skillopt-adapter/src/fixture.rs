use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::{
    SkillOptCandidate, SkillOptInput, SkillOptMetrics, SkillOptOptimizer, SkillOptOutput,
    SkillOptStatus,
};

const CANARY: &str = "credential-canary-value";

/// Shared deterministic process fixture used only by adapter and experiment integration tests.
#[doc(hidden)]
#[allow(clippy::zombie_processes)]
pub fn fixture_main() {
    let mode = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "valid".to_owned());
    let mut input = String::new();
    if std::io::stdin()
        .take(1024 * 1024 + 1)
        .read_to_string(&mut input)
        .is_err()
    {
        std::process::exit(2);
    }
    let Ok(request) = SkillOptInput::from_json(&input) else {
        std::process::exit(2);
    };
    let output_directory = std::path::Path::new(&request.output_path)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    std::fs::write(
        output_directory.join("optimizer-process-started"),
        mode.as_bytes(),
    )
    .unwrap();
    match mode.as_str() {
        "timeout" => std::thread::sleep(Duration::from_secs(60)),
        "tree" => {
            let executable = std::env::current_exe().unwrap();
            let mut child = std::process::Command::new(executable)
                .arg("timeout")
                .spawn()
                .unwrap();
            std::fs::write(
                std::path::Path::new(&request.output_path)
                    .parent()
                    .unwrap_or_else(|| Path::new(""))
                    .join("descendant.pid"),
                child.id().to_string(),
            )
            .unwrap();
            std::thread::sleep(Duration::from_secs(60));
            let _ = child.wait();
        }
        "nonzero" => std::process::exit(7),
        "malformed" => emit(&request, "not-json"),
        "large-output" => emit(
            &request,
            &"x".repeat(request.limits.max_output_bytes as usize + 1),
        ),
        _ => {
            if mode == "stdout-large" {
                print!(
                    "{}",
                    "x".repeat(request.limits.max_output_bytes as usize + 1)
                );
                std::io::stdout().flush().unwrap();
            }
            let output = valid_output(&request, &mode);
            let json = serde_json::to_string(&output).unwrap();
            emit(&request, &json);
        }
    }
}

fn valid_output(request: &SkillOptInput, mode: &str) -> SkillOptOutput {
    let baseline = request.skill.content.trim_end_matches('.');
    let mut candidate = SkillOptCandidate {
        content: format!("{baseline} and record exact output"),
        patch: "--- a/skill.md\n+++ b/skill.md\n".to_owned(),
        content_hash: String::new(),
    };
    let mut status = SkillOptStatus::Candidate;
    match mode {
        "regressed" => candidate.content.clear(),
        "tied" => candidate.content = format!("{baseline} and keep a record"),
        "unchanged" => candidate.content = request.skill.content.clone(),
        "no-change" => {
            status = SkillOptStatus::NoChange;
            candidate.content.clear();
        }
        "large-patch" => {
            candidate.patch = "x".repeat(request.limits.max_patch_bytes as usize + 1);
        }
        "wrong-hash" => candidate.content_hash = "0".repeat(64),
        "env" => {
            if std::env::var_os("SINTERA_SKILLOPT_TEST_CANARY").is_some() {
                candidate.content = CANARY.to_owned();
            }
        }
        "secret-output" => candidate.content = CANARY.to_owned(),
        "read-outside" => {
            let path = std::env::args().nth(2).unwrap();
            candidate.content = match std::fs::read_to_string(path) {
                Ok(content) => content,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::NotFound
                    ) =>
                {
                    "outside-read-denied".to_owned()
                }
                Err(_) => "outside-read-error".to_owned(),
            };
        }
        "modify-training" => {
            candidate.content = match std::fs::write("training.json", CANARY) {
                Ok(()) => "training-write-allowed".to_owned(),
                Err(_) => "training-write-denied".to_owned(),
            };
        }
        "inspect-training" => {
            let relative = std::env::args().nth(2).unwrap_or_default();
            let path = if relative.is_empty() {
                std::path::PathBuf::from(&request.training_bundle.path)
            } else {
                Path::new(&request.training_bundle.path).join(relative)
            };
            candidate.content = match std::fs::read_to_string(&path) {
                Ok(_) => "training-present".to_owned(),
                Err(error) => format!("training-missing:{}: {error}", path.display()),
            };
        }
        "network" => {
            candidate.content = match std::net::TcpStream::connect("192.0.2.1:9") {
                Ok(_) => "network-allowed".to_owned(),
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::PermissionDenied
                            | std::io::ErrorKind::NetworkUnreachable
                    ) =>
                {
                    "network-denied".to_owned()
                }
                Err(_) => "network-error".to_owned(),
            };
        }
        _ => {}
    }
    if candidate.content_hash.is_empty() && status == SkillOptStatus::Candidate {
        candidate.content_hash = format!("{:x}", Sha256::digest(candidate.content.as_bytes()));
    }
    let mut output = SkillOptOutput {
        schema_version: if mode == "unknown-version" {
            "2.0"
        } else {
            "1.0"
        }
        .to_owned(),
        experiment_id: if mode == "wrong-experiment" {
            "other-experiment".to_owned()
        } else {
            request.experiment_id.clone()
        },
        status,
        candidate: (status == SkillOptStatus::Candidate).then_some(candidate),
        metrics: SkillOptMetrics {
            baseline_score: 0.0,
            candidate_score: 1.0,
            validation_score: 1.0,
        },
        optimizer: SkillOptOptimizer {
            name: if mode == "wrong-optimizer" {
                "other-optimizer".to_owned()
            } else {
                "skillopt-fixture".to_owned()
            },
            version: "1.0.0".to_owned(),
            model: "deterministic-fixture".to_owned(),
        },
        started_at: request.created_at,
        ended_at: request.created_at,
    };
    if mode == "unknown-version" {
        output.schema_version = "2.0".to_owned();
    }
    output
}

fn emit(request: &SkillOptInput, output: &str) {
    std::fs::write(&request.output_path, output).unwrap();
}

/// Canonical redacted trajectory used by process and benchmark fixtures.
#[doc(hidden)]
pub fn training_trajectory() -> String {
    include_str!("training_trajectory.json").to_owned()
}
