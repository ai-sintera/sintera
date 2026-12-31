use std::path::PathBuf;
use std::time::SystemTime;

use sha2::{Digest, Sha256};
use sintera_domain::{
    ErrorCode, Experiment, ExperimentState, SkillBenchmark, SkillDecisionKind, SkillVersion,
    SkillVersionStatus,
};
use sintera_skillopt_adapter::{
    SkillOptAdapter, SkillOptCandidate, SkillOptLimits, SkillOptMetrics, SkillOptOptimizer,
    SkillOptOutput, SkillOptStatus, TrainingBundleRef,
};
use sintera_skills::{
    SkillExperimentRequest, candidate_version_id, ensure_fixture_baseline, experiment_output_path,
    fixture_benchmark, promote_experiment, replay_decision, rollback_skill, run_experiment,
    skill_experiment_id,
};
use sintera_storage::Store;

struct Fixture {
    root: PathBuf,
    store: Store,
    baseline: sintera_domain::SkillVersion,
    benchmark: SkillBenchmark,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "sintera-skill-evaluation-{name}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("output")).unwrap();
        std::fs::write(
            root.join("training.json"),
            sintera_skillopt_adapter::fixture::training_trajectory(),
        )
        .unwrap();
        let mut store = Store::open(root.join("sintera.db")).unwrap();
        let baseline = ensure_fixture_baseline(&mut store).unwrap();
        let benchmark = fixture_benchmark().unwrap();
        Self {
            root,
            store,
            baseline,
            benchmark,
        }
    }

    fn request(&self) -> SkillExperimentRequest {
        SkillExperimentRequest {
            benchmark: self.benchmark.clone(),
            candidate_version: "0.2.0".to_owned(),
            training_bundle: TrainingBundleRef {
                path: "training.json".to_owned(),
                sha256: hash(sintera_skillopt_adapter::fixture::training_trajectory().as_bytes()),
                trajectory_count: 1,
                manifest_hash: self.benchmark.training.manifest_hash.clone(),
            },
            staging_root: self.root.clone(),
            output_path: "output/result.json".to_owned(),
            limits: SkillOptLimits {
                max_input_bytes: 65_536,
                max_patch_bytes: 4096,
                max_output_bytes: 16_384,
                timeout_seconds: 1,
            },
            created_at: sintera_domain::OffsetDateTime::UNIX_EPOCH,
        }
    }

    fn adapter(&self, program: &str, arguments: Vec<String>) -> SkillOptAdapter {
        let process_hash = SkillOptAdapter::process_identity(program).unwrap();
        SkillOptAdapter::new(
            program,
            arguments,
            "skillopt-fixture",
            "1.0.0",
            "deterministic-fixture",
            &process_hash,
        )
        .unwrap()
    }

    fn fixture_adapter(&self, mode: &str) -> SkillOptAdapter {
        self.adapter(
            env!("CARGO_BIN_EXE_sintera-skillopt-experiment-fixture"),
            vec![mode.to_owned()],
        )
    }

    fn write_output(&self, path: &str, experiment_id: &str, content: &str, status: SkillOptStatus) {
        let candidate = SkillOptCandidate {
            content: content.to_owned(),
            patch: "--- a/skill.md\n+++ b/skill.md\n".to_owned(),
            content_hash: hash(content.as_bytes()),
        };
        let output = SkillOptOutput {
            schema_version: "1.0".to_owned(),
            experiment_id: experiment_id.to_owned(),
            status,
            candidate: (status == SkillOptStatus::Candidate).then_some(candidate),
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
            started_at: sintera_domain::OffsetDateTime::UNIX_EPOCH,
            ended_at: sintera_domain::OffsetDateTime::UNIX_EPOCH,
        };
        let output_path = self.root.join(path);
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(output_path, serde_json::to_string(&output).unwrap()).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn improving_candidate_promotes_replays_and_rolls_back_exact_hash() {
    let mut fixture = Fixture::new("improving");
    let request = fixture.request();
    let adapter = fixture.fixture_adapter("valid");
    let experiment = run_experiment(&mut fixture.store, &adapter, request.clone()).unwrap();
    assert_eq!(experiment.state, ExperimentState::Validating);
    let evaluation = experiment.evaluation.clone().unwrap();
    assert_eq!(evaluation.baseline_held_out_score, Some(0.5));
    assert_eq!(evaluation.candidate_held_out_score, 1.0);
    assert!(evaluation.gate_failures.is_empty());
    assert!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()
            .is_empty()
    );

    let promoted = promote_experiment(&mut fixture.store, &experiment.id).unwrap();
    let promoted_again = promote_experiment(&mut fixture.store, &experiment.id).unwrap();
    assert_eq!(promoted, promoted_again);
    assert_eq!(
        promoted.content_hash,
        hash(b"Run checks and record exact output")
    );
    assert_eq!(promoted.status, SkillVersionStatus::Accepted);
    assert_eq!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()
            .len(),
        1
    );
    let restored = rollback_skill(
        &mut fixture.store,
        &fixture.baseline.skill_id,
        &fixture.baseline.version_id,
    )
    .unwrap();
    assert_eq!(restored.content_hash, fixture.baseline.content_hash);
    assert_eq!(restored.status, SkillVersionStatus::Accepted);
    let decisions = fixture
        .store
        .skill_decisions(&fixture.baseline.skill_id)
        .unwrap();
    assert_eq!(decisions.len(), 2);
    assert_eq!(decisions[1].kind, SkillDecisionKind::RolledBack);
    for decision in decisions {
        assert_eq!(
            replay_decision(&fixture.store, &decision.decision_id).unwrap(),
            decision
        );
    }
    let stale = promote_experiment(&mut fixture.store, &experiment.id).unwrap_err();
    assert_eq!(stale.code(), ErrorCode::PromotionGateFailed);
    assert_eq!(
        fixture
            .store
            .skill(&fixture.baseline.skill_id)
            .unwrap()
            .unwrap()
            .current_version_id,
        fixture.baseline.version_id
    );
    let resumed = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(resumed.state, ExperimentState::Promoted);
}

#[test]
fn regressed_tied_unchanged_and_insufficient_candidates_are_rejected() {
    for (name, expected) in [
        ("regressed", "held_out_regression"),
        ("tied", "tied_held_out_score"),
        ("unchanged", "unchanged_candidate"),
    ] {
        let mut fixture = Fixture::new(name);
        let request = fixture.request();
        let adapter = fixture.fixture_adapter(name);
        let experiment = run_experiment(&mut fixture.store, &adapter, request).unwrap();
        assert_eq!(experiment.state, ExperimentState::Rejected, "case {name}");
        assert_eq!(
            fixture
                .store
                .skill(&fixture.baseline.skill_id)
                .unwrap()
                .unwrap()
                .current_version_id,
            fixture.baseline.version_id
        );
        let decisions = fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap();
        assert_eq!(decisions.len(), 1);
        assert_eq!(decisions[0].reason_code, expected);
        assert_eq!(decisions[0].kind, SkillDecisionKind::Rejected);
        assert!(promote_experiment(&mut fixture.store, &experiment.id).is_err());
    }

    let mut fixture = Fixture::new("insufficient");
    let mut request = fixture.request();
    request.benchmark.held_out.minimum_cases = 3;
    request.benchmark.seal().unwrap();
    let adapter = fixture.fixture_adapter("valid");
    let experiment = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(experiment.state, ExperimentState::Rejected);
    let decisions = fixture
        .store
        .skill_decisions(&fixture.baseline.skill_id)
        .unwrap();
    assert_eq!(decisions[0].reason_code, "insufficient_held_out_data");
}

#[test]
fn malformed_timeout_and_no_change_record_adapter_rejection_without_candidate_import() {
    let mut fixture = Fixture::new("malformed");
    let request = fixture.request();
    let adapter = fixture.fixture_adapter("malformed");
    let experiment = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(experiment.state, ExperimentState::Rejected);
    assert!(experiment.candidate_version_id.is_none());
    assert_eq!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()[0]
            .reason_code,
        "adapter_contract_validation_failed"
    );

    let mut fixture = Fixture::new("timeout");
    let request = fixture.request();
    let adapter = fixture.fixture_adapter("timeout");
    let experiment = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(experiment.state, ExperimentState::Rejected);
    assert!(experiment.candidate_version_id.is_none());
    assert_eq!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()[0]
            .reason_code,
        "adapter_process_timeout"
    );

    let mut fixture = Fixture::new("no-change");
    let request = fixture.request();
    let adapter = fixture.fixture_adapter("no-change");
    let experiment = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(experiment.state, ExperimentState::Rejected);
    assert_eq!(
        fixture
            .store
            .skill_decisions(&fixture.baseline.skill_id)
            .unwrap()[0]
            .reason_code,
        "adapter_no_change"
    );
}

#[test]
fn existing_output_resumes_without_launching_another_process() {
    let mut fixture = Fixture::new("resume");
    let request = fixture.request();
    let adapter = fixture.adapter("/bin/false", vec![]);
    let experiment_id = skill_experiment_id(
        &request.benchmark.baseline_version_id,
        &request,
        &adapter.optimizer().process_hash,
    );
    fixture.write_output(
        &experiment_output_path(&request.output_path, &experiment_id).unwrap(),
        &experiment_id,
        "Run checks and record exact output.",
        SkillOptStatus::Candidate,
    );
    let experiment = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(experiment.state, ExperimentState::Validating);
}

#[test]
fn candidate_attachment_is_reused_during_crash_resume() {
    let mut fixture = Fixture::new("resume-attached");
    let request = fixture.request();
    let adapter = fixture.adapter("/bin/false", vec![]);
    let experiment_id = skill_experiment_id(
        &request.benchmark.baseline_version_id,
        &request,
        &adapter.optimizer().process_hash,
    );
    let content = "Run checks and record exact output";
    let candidate = SkillVersion::new(
        &fixture.baseline.skill_id,
        candidate_version_id(&fixture.baseline.skill_id, content),
        "0.2.0",
        content,
        Some(fixture.baseline.version_id.clone()),
        SkillVersionStatus::Candidate,
        request.created_at,
    )
    .unwrap();
    fixture.store.register_candidate(candidate.clone()).unwrap();
    let mut experiment = Experiment::new(
        &experiment_id,
        &fixture.baseline.skill_id,
        &fixture.baseline.version_id,
        &request.benchmark.training.manifest_hash,
        &request.benchmark.held_out.manifest_hash,
        request.benchmark.seed,
        request.created_at,
    )
    .unwrap();
    experiment.begin_baseline().unwrap();
    fixture.store.save_experiment(experiment.clone()).unwrap();
    experiment.begin_optimizing().unwrap();
    fixture.store.save_experiment(experiment.clone()).unwrap();
    experiment.attach_candidate(candidate.version_id).unwrap();
    fixture.store.save_experiment(experiment).unwrap();
    fixture.write_output(
        &experiment_output_path(&request.output_path, &experiment_id).unwrap(),
        &experiment_id,
        content,
        SkillOptStatus::Candidate,
    );
    let resumed = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(resumed.state, ExperimentState::Validating);
    assert!(resumed.evaluation.unwrap().gate_failures.is_empty());
}

#[test]
fn failed_validating_resume_preserves_unrelated_current_and_replays_history() {
    let mut fixture = Fixture::new("stale-baseline");
    let mut request = fixture.request();
    request.benchmark.seed = 43;
    request.benchmark.seal().unwrap();
    let adapter = fixture.fixture_adapter("regressed");
    let candidate = SkillVersion::new(
        &fixture.baseline.skill_id,
        candidate_version_id(&fixture.baseline.skill_id, ""),
        "0.2.0",
        "",
        Some(fixture.baseline.version_id.clone()),
        SkillVersionStatus::Candidate,
        request.created_at,
    )
    .unwrap();
    fixture.store.register_candidate(candidate.clone()).unwrap();
    let experiment_id = skill_experiment_id(
        &request.benchmark.baseline_version_id,
        &request,
        &adapter.optimizer().process_hash,
    );
    let mut experiment = Experiment::new(
        &experiment_id,
        &fixture.baseline.skill_id,
        &fixture.baseline.version_id,
        &request.benchmark.training.manifest_hash,
        &request.benchmark.held_out.manifest_hash,
        request.benchmark.seed,
        request.created_at,
    )
    .unwrap();
    experiment.begin_baseline().unwrap();
    fixture.store.save_experiment(experiment.clone()).unwrap();
    experiment.begin_optimizing().unwrap();
    fixture.store.save_experiment(experiment.clone()).unwrap();
    experiment
        .attach_candidate(candidate.version_id.clone())
        .unwrap();
    fixture.store.save_experiment(experiment.clone()).unwrap();
    let evaluation = sintera_evaluator::evaluate_skill(sintera_evaluator::SkillEvaluationRequest {
        baseline: Some(fixture.baseline.clone()),
        candidate: candidate.clone(),
        benchmark: request.benchmark.clone(),
        training_bundle_hash: request.training_bundle.sha256.clone(),
        optimizer: adapter.optimizer().clone(),
        evaluated_at: sintera_domain::OffsetDateTime::now_utc(),
    })
    .unwrap();
    experiment.attach_evaluation(evaluation).unwrap();
    fixture.store.save_experiment(experiment).unwrap();

    let mut improving_request = fixture.request();
    improving_request.candidate_version = "0.3.0".to_owned();
    let improving_adapter = fixture.fixture_adapter("valid");
    let improving =
        run_experiment(&mut fixture.store, &improving_adapter, improving_request).unwrap();
    let promoted = promote_experiment(&mut fixture.store, &improving.id).unwrap();
    let current = ensure_fixture_baseline(&mut fixture.store).unwrap();
    assert_eq!(current.version_id, promoted.version_id);
    assert_eq!(current.status, SkillVersionStatus::Accepted);

    let resumed = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(resumed.state, ExperimentState::Rejected);
    assert_eq!(
        fixture
            .store
            .skill(&fixture.baseline.skill_id)
            .unwrap()
            .unwrap()
            .current_version_id,
        promoted.version_id
    );
    assert_eq!(
        fixture
            .store
            .skill_version(&candidate.version_id)
            .unwrap()
            .unwrap()
            .status,
        SkillVersionStatus::Rejected
    );
    let decisions = fixture
        .store
        .skill_decisions(&fixture.baseline.skill_id)
        .unwrap();
    assert_eq!(decisions.len(), 2);
    assert!(
        decisions
            .iter()
            .any(|decision| decision.reason_code == "held_out_regression")
    );
    for decision in decisions {
        assert_eq!(
            replay_decision(&fixture.store, &decision.decision_id).unwrap(),
            decision
        );
    }
}

#[test]
fn optimizing_resume_after_superseded_baseline_evaluates_and_rejects() {
    let mut fixture = Fixture::new("optimizing-stale-baseline");
    let mut request = fixture.request();
    request.benchmark.seed = 43;
    request.benchmark.seal().unwrap();
    request.output_path = "output/regressed.json".to_owned();
    let adapter = fixture.fixture_adapter("regressed");
    let candidate = SkillVersion::new(
        &fixture.baseline.skill_id,
        candidate_version_id(&fixture.baseline.skill_id, ""),
        "0.2.0",
        "",
        Some(fixture.baseline.version_id.clone()),
        SkillVersionStatus::Candidate,
        request.created_at,
    )
    .unwrap();
    fixture.store.register_candidate(candidate.clone()).unwrap();
    let experiment_id = skill_experiment_id(
        &request.benchmark.baseline_version_id,
        &request,
        &adapter.optimizer().process_hash,
    );
    let mut experiment = Experiment::new(
        &experiment_id,
        &fixture.baseline.skill_id,
        &fixture.baseline.version_id,
        &request.benchmark.training.manifest_hash,
        &request.benchmark.held_out.manifest_hash,
        request.benchmark.seed,
        request.created_at,
    )
    .unwrap();
    experiment.begin_baseline().unwrap();
    fixture.store.save_experiment(experiment.clone()).unwrap();
    experiment.begin_optimizing().unwrap();
    fixture.store.save_experiment(experiment.clone()).unwrap();
    experiment
        .attach_candidate(candidate.version_id.clone())
        .unwrap();
    fixture.store.save_experiment(experiment).unwrap();
    fixture.write_output(
        &experiment_output_path(&request.output_path, &experiment_id).unwrap(),
        &experiment_id,
        "",
        SkillOptStatus::Candidate,
    );

    let mut improving_request = fixture.request();
    improving_request.candidate_version = "0.3.0".to_owned();
    let improving_adapter = fixture.fixture_adapter("valid");
    let improving =
        run_experiment(&mut fixture.store, &improving_adapter, improving_request).unwrap();
    let promoted = promote_experiment(&mut fixture.store, &improving.id).unwrap();
    let resumed = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    assert_eq!(resumed.state, ExperimentState::Rejected);
    assert_eq!(
        fixture
            .store
            .skill(&fixture.baseline.skill_id)
            .unwrap()
            .unwrap()
            .current_version_id,
        promoted.version_id
    );
    assert_eq!(
        fixture
            .store
            .skill_version(&candidate.version_id)
            .unwrap()
            .unwrap()
            .status,
        SkillVersionStatus::Rejected
    );
    let decisions = fixture
        .store
        .skill_decisions(&fixture.baseline.skill_id)
        .unwrap();
    assert_eq!(decisions.len(), 2);
    for decision in decisions {
        assert_eq!(
            replay_decision(&fixture.store, &decision.decision_id).unwrap(),
            decision
        );
    }
}

#[test]
fn missing_baseline_and_unpinned_evaluator_fail_before_process_launch() {
    let mut fixture = Fixture::new("missing-baseline");
    let mut request = fixture.request();
    request.benchmark.baseline_version_id = "missing".to_owned();
    request.benchmark.seal().unwrap();
    let adapter = fixture.fixture_adapter("valid");
    let error = run_experiment(&mut fixture.store, &adapter, request).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
    assert!(!fixture.root.join("output/result.json").exists());

    let mut fixture = Fixture::new("wrong-evaluator");
    let mut request = fixture.request();
    request.benchmark.evaluator.content_hash = "0".repeat(64);
    request.benchmark.seal().unwrap();
    let adapter = fixture.fixture_adapter("valid");
    let error = run_experiment(&mut fixture.store, &adapter, request).unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(!fixture.root.join("output/result.json").exists());
}

#[test]
fn rollback_requires_previous_accepted_content() {
    let mut fixture = Fixture::new("rollback-guard");
    let error = rollback_skill(
        &mut fixture.store,
        &fixture.baseline.skill_id,
        &fixture.baseline.version_id,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidTransition);
}

#[test]
fn lineage_and_decision_mirror_mismatches_fail_replay() {
    let mut fixture = Fixture::new("mirror-guards");
    let request = fixture.request();
    let adapter = fixture.fixture_adapter("valid");
    let experiment = run_experiment(&mut fixture.store, &adapter, request).unwrap();
    promote_experiment(&mut fixture.store, &experiment.id).unwrap();
    rollback_skill(
        &mut fixture.store,
        &fixture.baseline.skill_id,
        &fixture.baseline.version_id,
    )
    .unwrap();
    let connection =
        sintera_storage::rusqlite::Connection::open(fixture.root.join("sintera.db")).unwrap();
    connection
        .execute_batch("DROP TRIGGER skill_versions_document_update_guard")
        .unwrap();
    connection
        .execute(
            "UPDATE skill_versions SET document = json_set(document, '$.created_at', '1970-01-01T00:00:01Z') WHERE id = ?1",
            [fixture.baseline.version_id.clone()],
        )
        .unwrap();
    assert!(
        fixture
            .store
            .skill_version(&fixture.baseline.version_id)
            .is_err()
    );
    connection
        .execute_batch("DROP TRIGGER skill_decisions_immutable_update")
        .unwrap();
    let decision_id = fixture
        .store
        .skill_decisions(&fixture.baseline.skill_id)
        .unwrap()[0]
        .decision_id
        .clone();
    connection
        .execute(
            "UPDATE skill_decisions SET created_at = 'tampered' WHERE id = ?1",
            [decision_id.clone()],
        )
        .unwrap();
    assert!(fixture.store.skill_decision(&decision_id).is_err());
    assert!(replay_decision(&fixture.store, &decision_id).is_err());
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
