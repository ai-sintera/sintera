use std::path::PathBuf;

use serde_json::Value;
use sha2::{Digest, Sha256};
use sintera_domain::{DomainError, DomainResult, ErrorCode, ExperimentState};
use sintera_skillopt_adapter::{SkillOptAdapter, SkillOptLimits, TrainingBundleRef};
use sintera_skills::{
    SkillExperimentRequest, ensure_fixture_baseline, fixture_benchmark, run_experiment,
};
use sintera_storage::Store;

fn main() {
    let arguments = std::env::args().collect::<Vec<_>>();
    if arguments.get(1).map(String::as_str) == Some("orchestrate") {
        if arguments.len() != 4 {
            eprintln!("usage: sintera-skillopt-experiment-fixture orchestrate <empty-root> <mode>");
            std::process::exit(2);
        }
        match orchestrate(&arguments[2], &arguments[3]) {
            Ok(result) => println!("{}", serde_json::to_string(&result).unwrap()),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(4);
            }
        }
    } else {
        sintera_skillopt_adapter::fixture::fixture_main();
    }
}

fn orchestrate(root: &str, mode: &str) -> DomainResult<Value> {
    let root = PathBuf::from(root);
    if !root.is_dir()
        || std::fs::read_dir(&root)
            .map_err(|_| execution_error("orchestration root cannot be read"))?
            .next()
            .is_some()
    {
        return Err(DomainError::validation(
            "orchestration root must be an existing empty directory",
        ));
    }
    std::fs::create_dir_all(root.join("output"))
        .map_err(|_| execution_error("orchestration output directory cannot be created"))?;
    std::fs::create_dir_all(root.join(".sintera"))
        .map_err(|_| execution_error("orchestration registry directory cannot be created"))?;
    let trajectory = sintera_skillopt_adapter::fixture::training_trajectory();
    std::fs::write(root.join("training.json"), &trajectory)
        .map_err(|_| execution_error("orchestration training input cannot be written"))?;
    let mut store = Store::open(root.join(".sintera/sintera.db"))
        .map_err(|error| execution_error(&format!("orchestration store failed: {error}")))?;
    ensure_fixture_baseline(&mut store)?;
    let mut benchmark = fixture_benchmark()?;
    let optimizer_mode = match mode {
        "improving" | "insufficient" => "valid",
        "regressed" | "tied" | "unchanged" | "malformed" | "timeout" | "no-change" => mode,
        _ => {
            return Err(DomainError::validation(
                "orchestration mode must be improving, regressed, tied, unchanged, malformed, timeout, no-change, or insufficient",
            ));
        }
    };
    if mode == "insufficient" {
        benchmark.held_out.minimum_cases = benchmark.held_out.cases.len() as u64 + 1;
        benchmark.seal()?;
    }
    let executable = std::env::current_exe()
        .map_err(|_| execution_error("fixture executable path is unavailable"))?;
    let process_hash = SkillOptAdapter::process_identity(&executable)?;
    let adapter = SkillOptAdapter::new(
        &executable,
        vec![optimizer_mode.to_owned()],
        "skillopt-fixture",
        "1.0.0",
        "deterministic-fixture",
        &process_hash,
    )?
    .with_approved_environment_secrets()?;
    let request = SkillExperimentRequest {
        benchmark: benchmark.clone(),
        candidate_version: "0.2.0".to_owned(),
        training_bundle: TrainingBundleRef {
            path: "training.json".to_owned(),
            sha256: sha256(trajectory.as_bytes()),
            trajectory_count: 1,
            manifest_hash: benchmark.training.manifest_hash.clone(),
        },
        staging_root: root.clone(),
        output_path: "output/result.json".to_owned(),
        limits: SkillOptLimits {
            max_input_bytes: 65_536,
            max_patch_bytes: 4096,
            max_output_bytes: 16_384,
            timeout_seconds: 1,
        },
        created_at: sintera_domain::OffsetDateTime::UNIX_EPOCH,
    };
    let experiment = run_experiment(&mut store, &adapter, request)?;
    let expected_state = if mode == "improving" {
        ExperimentState::Validating
    } else {
        ExperimentState::Rejected
    };
    if experiment.state != expected_state {
        return Err(DomainError::new(
            ErrorCode::PromotionGateFailed,
            format!(
                "orchestration mode {mode} reached {:?}, expected {expected_state:?}",
                experiment.state
            ),
        ));
    }
    let result = serde_json::json!({
        "schema_version": "1.0",
        "mode": mode,
        "experiment_id": experiment.id,
        "skill_id": experiment.skill_id,
        "baseline_version_id": experiment.baseline_version_id,
        "candidate_version_id": experiment.candidate_version_id,
        "experiment_state": experiment.state,
        "staging_root": root,
        "optimizer_executable": executable,
    });
    Ok(result)
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn execution_error(message: &str) -> DomainError {
    DomainError::new(ErrorCode::ExecutionFailed, message)
}
