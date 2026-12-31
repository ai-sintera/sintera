use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use sha2::{Digest, Sha256};
use sintera_domain::{Experiment, ExperimentState, SkillVersion, SkillVersionStatus};
use sintera_skillopt_adapter::{
    SkillOptAdapter, SkillOptCandidate, SkillOptLimits, SkillOptMetrics, SkillOptOptimizer,
    SkillOptOutput, SkillOptStatus, TrainingBundleRef,
};
use sintera_skills::{
    SkillExperimentRequest, ensure_fixture_baseline, experiment_output_path, fixture_benchmark,
    run_experiment, skill_experiment_id,
};
use sintera_storage::Store;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
const IMPROVED: &str = "Run checks and record exact output";

struct Fixture {
    root: PathBuf,
    store: Store,
    baseline: SkillVersion,
    request: SkillExperimentRequest,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sintera-cli-skill-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("output")).unwrap();
        std::fs::create_dir_all(root.join(".sintera")).unwrap();
        std::fs::write(
            root.join("training.json"),
            sintera_skillopt_adapter::fixture::training_trajectory(),
        )
        .unwrap();
        let mut store = Store::open(root.join(".sintera/sintera.db")).unwrap();
        let baseline = ensure_fixture_baseline(&mut store).unwrap();
        let benchmark = fixture_benchmark().unwrap();
        let request = SkillExperimentRequest {
            benchmark: benchmark.clone(),
            candidate_version: "0.2.0".to_owned(),
            training_bundle: TrainingBundleRef {
                path: "training.json".to_owned(),
                sha256: hash(sintera_skillopt_adapter::fixture::training_trajectory().as_bytes()),
                trajectory_count: 1,
                manifest_hash: benchmark.training.manifest_hash,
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
        Self {
            root,
            store,
            baseline,
            request,
        }
    }

    fn adapter(&self) -> SkillOptAdapter {
        let process_hash = SkillOptAdapter::process_identity("/bin/false").unwrap();
        SkillOptAdapter::new(
            "/bin/false",
            vec![],
            "skillopt-fixture",
            "1.0.0",
            "deterministic-fixture",
            &process_hash,
        )
        .unwrap()
    }

    fn experiment_id(&self, adapter: &SkillOptAdapter) -> String {
        skill_experiment_id(
            &self.baseline.version_id,
            &self.request,
            &adapter.optimizer().process_hash,
        )
    }

    fn improving(&mut self) -> Experiment {
        let adapter = self.adapter();
        let experiment_id = self.experiment_id(&adapter);
        let candidate = SkillOptCandidate {
            content: IMPROVED.to_owned(),
            patch: "--- a/skill.md\n+++ b/skill.md\n".to_owned(),
            content_hash: hash(IMPROVED.as_bytes()),
        };
        let output = SkillOptOutput {
            schema_version: "1.0".to_owned(),
            experiment_id: experiment_id.clone(),
            status: SkillOptStatus::Candidate,
            candidate: Some(candidate),
            metrics: SkillOptMetrics {
                baseline_score: 0.0,
                candidate_score: 1.0,
                validation_score: 1.0,
            },
            optimizer: SkillOptOptimizer {
                name: "skillopt-fixture".to_owned(),
                version: "1.0.0".to_owned(),
                model: "deterministic-fixture".to_owned(),
            },
            started_at: self.request.created_at,
            ended_at: self.request.created_at,
        };
        let output_path = self
            .root
            .join(experiment_output_path(&self.request.output_path, &experiment_id).unwrap());
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(output_path, serde_json::to_string(&output).unwrap()).unwrap();
        let experiment = run_experiment(&mut self.store, &adapter, self.request.clone()).unwrap();
        assert_eq!(experiment.state, ExperimentState::Validating);
        experiment
    }

    fn rejected(&mut self) -> Experiment {
        let adapter = self.adapter();
        let experiment_id = self.experiment_id(&adapter);
        let output_path = self
            .root
            .join(experiment_output_path(&self.request.output_path, &experiment_id).unwrap());
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(output_path, "not-json").unwrap();
        let experiment = run_experiment(&mut self.store, &adapter, self.request.clone()).unwrap();
        assert_eq!(experiment.state, ExperimentState::Rejected);
        experiment
    }

    fn invoke(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sintera"))
            .args(arguments)
            .current_dir(&self.root)
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn skill_promote_and_rollback_commands_return_auditable_manifests() {
    let mut fixture = Fixture::new();
    let experiment = fixture.improving();
    let output = fixture.invoke(&["skill", "promote", &experiment.id, "--json"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let promoted: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(promoted["schema_version"], "1.0");
    assert_eq!(promoted["status"], "accepted");
    assert_eq!(promoted["content_hash"], hash(IMPROVED.as_bytes()));
    assert!(promoted.get("content").is_none());

    let output = fixture.invoke(&[
        "skill",
        "rollback",
        &fixture.baseline.skill_id,
        "--to",
        &fixture.baseline.version_id,
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let restored: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(restored["status"], "accepted");
    assert_eq!(restored["content_hash"], fixture.baseline.content_hash);
    assert_eq!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()
            .len(),
        2
    );

    let output = fixture.invoke(&["skill", "promote", &experiment.id, "--json"]);
    assert_eq!(output.status.code(), Some(4));
    assert_eq!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()
            .len(),
        2
    );
    let output = fixture.invoke(&[
        "skill",
        "rollback",
        &fixture.baseline.skill_id,
        "--to",
        &fixture.baseline.version_id,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn rejected_promotion_and_invalid_rollback_fail_without_state_mutation() {
    let mut fixture = Fixture::new();
    let experiment = fixture.rejected();
    let output = fixture.invoke(&["skill", "promote", &experiment.id, "--json"]);
    assert_eq!(output.status.code(), Some(4));
    assert_eq!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        fixture
            .store
            .skill(&fixture.baseline.skill_id)
            .unwrap()
            .unwrap()
            .current_version_id,
        fixture.baseline.version_id
    );

    let output = fixture.invoke(&["skill", "promote", &experiment.id, "--skip-validation"]);
    assert_eq!(output.status.code(), Some(2));
    let output = fixture.invoke(&["skill", "promote", "unknown-experiment", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let output = fixture.invoke(&[
        "skill",
        "rollback",
        &fixture.baseline.skill_id,
        "--to",
        &fixture.baseline.version_id,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(3));

    let candidate = SkillVersion::new(
        &fixture.baseline.skill_id,
        "candidate-unreviewed",
        "0.2.0",
        "candidate",
        Some(fixture.baseline.version_id.clone()),
        SkillVersionStatus::Candidate,
        sintera_domain::OffsetDateTime::UNIX_EPOCH,
    )
    .unwrap();
    fixture.store.register_candidate(candidate).unwrap();
    let output = fixture.invoke(&[
        "skill",
        "rollback",
        &fixture.baseline.skill_id,
        "--to",
        "candidate-unreviewed",
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn missing_registry_is_not_created_by_a_decision_command() {
    let root = std::env::temp_dir().join(format!(
        "sintera-cli-missing-registry-{}-{}",
        std::process::id(),
        NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&root).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sintera"))
        .args(["skill", "promote", "missing", "--json"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!root.join(".sintera/sintera.db").exists());
    let _ = std::fs::remove_dir_all(root);
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
