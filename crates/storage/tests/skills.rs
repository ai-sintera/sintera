use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::time::{Duration, SystemTime};

use sintera_domain::{
    ErrorCode, Experiment, ExperimentState, HeldOutSplit, Skill, SkillBenchmark, SkillCase,
    SkillDecision, SkillEvaluation, SkillOptimizerIdentity, SkillVersion, SkillVersionStatus,
    TrainingSplit, skill_evaluator_identity,
};
use sintera_storage::Store;

const BASELINE_CONTENT: &str = "Run checks.";
const IMPROVED_CONTENT: &str = "Run checks and record exact output.";

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new(name: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "sintera-skill-storage-{name}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn at(seconds: i64) -> sintera_domain::OffsetDateTime {
    sintera_domain::OffsetDateTime::UNIX_EPOCH + Duration::from_secs(seconds as u64)
}

fn genesis() -> (Skill, SkillVersion) {
    let version = SkillVersion::new(
        "skill-1",
        "version-1",
        "0.1.0",
        BASELINE_CONTENT,
        None,
        SkillVersionStatus::Accepted,
        at(0),
    )
    .unwrap();
    let skill = Skill::new("skill-1", "Fixture", "version-1", at(0)).unwrap();
    (skill, version)
}

fn candidate(id: &str, content: &str) -> SkillVersion {
    SkillVersion::new(
        "skill-1",
        id,
        "0.2.0",
        content,
        Some("version-1".to_owned()),
        SkillVersionStatus::Candidate,
        at(1),
    )
    .unwrap()
}

fn benchmark(baseline_id: &str) -> SkillBenchmark {
    let mut benchmark = SkillBenchmark {
        schema_version: "1.0".to_owned(),
        benchmark_id: "benchmark-1".to_owned(),
        skill_id: "skill-1".to_owned(),
        baseline_version_id: baseline_id.to_owned(),
        training: TrainingSplit {
            manifest_hash: "1".repeat(64),
            trajectory_count: 1,
            cases: vec![SkillCase {
                id: "train-1".to_owned(),
                required_text: "Run checks".to_owned(),
                forbidden_text: String::new(),
            }],
        },
        held_out: HeldOutSplit {
            manifest_hash: "2".repeat(64),
            minimum_cases: 2,
            cases: vec![
                SkillCase {
                    id: "held-1".to_owned(),
                    required_text: "Run checks".to_owned(),
                    forbidden_text: String::new(),
                },
                SkillCase {
                    id: "held-2".to_owned(),
                    required_text: "record exact output".to_owned(),
                    forbidden_text: String::new(),
                },
            ],
        },
        seed: 42,
        evaluator: skill_evaluator_identity(),
        metric: "required_text_accuracy".to_owned(),
        minimum_improvement: 0.0,
        content_hash: String::new(),
    };
    benchmark.seal().unwrap();
    benchmark
}

fn optimizer() -> SkillOptimizerIdentity {
    SkillOptimizerIdentity {
        name: "fixture".to_owned(),
        version: "1.0.0".to_owned(),
        model: "deterministic".to_owned(),
        process_hash: "3".repeat(64),
    }
}

fn evaluation(baseline: &SkillVersion, candidate: &SkillVersion) -> SkillEvaluation {
    SkillEvaluation::new(
        Some(baseline),
        candidate,
        benchmark(&baseline.version_id),
        "1".repeat(64),
        optimizer(),
        at(2),
    )
    .unwrap()
}

fn validating_experiment(
    store: &mut Store,
    id: &str,
    baseline: &SkillVersion,
    candidate: &SkillVersion,
) -> Experiment {
    let benchmark = benchmark(&baseline.version_id);
    let mut experiment = Experiment::new(
        id,
        &baseline.skill_id,
        &baseline.version_id,
        benchmark.training.manifest_hash,
        benchmark.held_out.manifest_hash,
        benchmark.seed,
        at(1),
    )
    .unwrap();
    experiment.begin_baseline().unwrap();
    store.save_experiment(experiment.clone()).unwrap();
    experiment.begin_optimizing().unwrap();
    store.save_experiment(experiment.clone()).unwrap();
    experiment
        .attach_candidate(candidate.version_id.clone())
        .unwrap();
    store.save_experiment(experiment.clone()).unwrap();
    experiment
        .attach_evaluation(evaluation(baseline, candidate))
        .unwrap();
    store.save_experiment(experiment.clone()).unwrap();
    experiment
}

#[test]
fn migration_two_preserves_run_tables_and_reopens_registry() {
    let directory = TempDirectory::new("migration");
    let path = directory.0.join("sintera.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch(include_str!("../src/initial_migration.sql"))
        .unwrap();
    assert_eq!(
        connection.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0)),
        Ok(1)
    );
    drop(connection);

    let mut store = Store::open(&path).unwrap();
    assert_eq!(store.migration_version().unwrap(), 2);
    let (skill, baseline) = genesis();
    store
        .register_skill(skill.clone(), baseline.clone())
        .unwrap();
    store
        .register_candidate(candidate("version-2", IMPROVED_CONTENT))
        .unwrap();
    drop(store);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.migration_version().unwrap(), 2);
    assert_eq!(store.skill("skill-1").unwrap(), Some(skill));
    assert_eq!(store.skill_version("version-1").unwrap(), Some(baseline));
    assert_eq!(store.skill_versions("skill-1").unwrap().len(), 2);
    assert!(store.snapshot("missing-run").unwrap().run.is_none());
}

#[test]
fn immutable_content_and_duplicate_identities_fail_closed() {
    let mut store = Store::in_memory().unwrap();
    let (skill, baseline) = genesis();
    store
        .register_skill(skill.clone(), baseline.clone())
        .unwrap();
    store.register_skill(skill, baseline.clone()).unwrap();
    let conflicting = SkillVersion::new(
        "skill-1",
        "version-1",
        "0.1.0",
        "changed",
        None,
        SkillVersionStatus::Accepted,
        at(0),
    )
    .unwrap();
    let error = store.register_candidate(conflicting).unwrap_err();
    assert_eq!(
        error.domain_code(),
        Some(ErrorCode::ContractValidationFailed)
    );
    let error = store
        .register_candidate(candidate("version-2", BASELINE_CONTENT))
        .and_then(|_| store.register_candidate(candidate("version-2", "different")))
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::EvidenceImmutable));
}

#[test]
fn improving_candidate_promotes_idempotently_and_rollback_restores_exact_hash() {
    let mut store = Store::in_memory().unwrap();
    let (skill, baseline) = genesis();
    store.register_skill(skill, baseline.clone()).unwrap();
    let candidate = candidate("version-2", IMPROVED_CONTENT);
    store.register_candidate(candidate.clone()).unwrap();
    let experiment = validating_experiment(&mut store, "experiment-1", &baseline, &candidate);
    let decision = SkillDecision::promoted(
        "decision-promote-1",
        &experiment.id,
        experiment.evaluation.clone().unwrap(),
        at(3),
    )
    .unwrap();
    store.record_skill_decision(decision.clone()).unwrap();
    store.record_skill_decision(decision).unwrap();
    assert_eq!(
        store.skill("skill-1").unwrap().unwrap().current_version_id,
        "version-2"
    );
    assert_eq!(
        store.skill_version("version-1").unwrap().unwrap().status,
        SkillVersionStatus::Superseded
    );
    assert_eq!(
        store.skill_version("version-2").unwrap().unwrap().status,
        SkillVersionStatus::Accepted
    );
    assert_eq!(
        store.experiment("experiment-1").unwrap().unwrap().state,
        ExperimentState::Promoted
    );

    let wrong_rollback = SkillDecision::rolled_back(
        "decision-rollback-wrong",
        "skill-1",
        "version-2",
        "version-1",
        "0".repeat(64),
        at(4),
    )
    .unwrap();
    assert!(store.record_skill_decision(wrong_rollback).is_err());
    assert_eq!(
        store.skill("skill-1").unwrap().unwrap().current_version_id,
        "version-2"
    );

    let rollback = SkillDecision::rolled_back(
        "decision-rollback-1",
        "skill-1",
        "version-2",
        "version-1",
        &baseline.content_hash,
        at(4),
    )
    .unwrap();
    store.record_skill_decision(rollback).unwrap();
    let restored = store.skill_version("version-1").unwrap().unwrap();
    assert_eq!(restored.content, BASELINE_CONTENT);
    assert_eq!(restored.content_hash, baseline.content_hash);
    assert_eq!(restored.status, SkillVersionStatus::Accepted);
    assert_eq!(
        store.skill_version("version-2").unwrap().unwrap().status,
        SkillVersionStatus::Superseded
    );
    assert_eq!(store.skill_decisions("skill-1").unwrap().len(), 2);
}

#[test]
fn regressed_candidate_is_rejected_without_changing_current() {
    let mut store = Store::in_memory().unwrap();
    let (skill, baseline) = genesis();
    store.register_skill(skill, baseline.clone()).unwrap();
    let candidate = candidate("version-2", "");
    store.register_candidate(candidate.clone()).unwrap();
    let experiment = validating_experiment(&mut store, "experiment-1", &baseline, &candidate);
    let evaluation = experiment.evaluation.clone().unwrap();
    assert!(
        evaluation
            .gate_failures
            .contains(&"held_out_regression".to_owned())
    );
    let rejected = SkillDecision::rejected(
        "decision-reject-1",
        &experiment.id,
        "skill-1",
        "held_out_regression",
        Some(baseline.version_id.clone()),
        Some(candidate.version_id.clone()),
        Some(candidate.content_hash.clone()),
        experiment.evaluation.clone(),
        at(3),
    )
    .unwrap();
    store.record_skill_decision(rejected).unwrap();
    assert_eq!(
        store.skill("skill-1").unwrap().unwrap().current_version_id,
        baseline.version_id
    );
    assert_eq!(
        store.skill_version("version-1").unwrap().unwrap().status,
        SkillVersionStatus::Accepted
    );
    assert_eq!(
        store.skill_version("version-2").unwrap().unwrap().status,
        SkillVersionStatus::Rejected
    );
    assert_eq!(
        store.experiment("experiment-1").unwrap().unwrap().state,
        ExperimentState::Rejected
    );
    let promote = SkillDecision::promoted(
        "decision-promote-regressed",
        &experiment.id,
        experiment.evaluation.unwrap(),
        at(4),
    );
    assert!(promote.is_err());
}

#[test]
fn concurrent_promotion_admits_only_one_candidate() {
    let directory = TempDirectory::new("concurrent");
    let path = directory.0.join("sintera.db");
    let mut store = Store::open(&path).unwrap();
    let (skill, baseline) = genesis();
    store.register_skill(skill, baseline.clone()).unwrap();
    let first = candidate("version-2", IMPROVED_CONTENT);
    let mut second = candidate(
        "version-3",
        "Run checks and record exact output for every case.",
    );
    second.version = "0.3.0".to_owned();
    store.register_candidate(first.clone()).unwrap();
    store.register_candidate(second.clone()).unwrap();
    let first_experiment = validating_experiment(&mut store, "experiment-1", &baseline, &first);
    let second_experiment = validating_experiment(&mut store, "experiment-2", &baseline, &second);
    drop(store);
    let first_decision = SkillDecision::promoted(
        "decision-1",
        &first_experiment.id,
        first_experiment.evaluation.unwrap(),
        at(3),
    )
    .unwrap();
    let second_decision = SkillDecision::promoted(
        "decision-2",
        &second_experiment.id,
        second_experiment.evaluation.unwrap(),
        at(3),
    )
    .unwrap();

    let barrier = Arc::new(Barrier::new(3));
    let mut handles = Vec::new();
    for decision in [first_decision, second_decision] {
        let path = path.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            let mut store = Store::open(path).unwrap();
            barrier.wait();
            store.record_skill_decision(decision)
        }));
    }
    barrier.wait();
    let first_result = handles.remove(0).join().unwrap();
    let second_result = handles.remove(0).join().unwrap();
    assert_eq!(
        usize::from(first_result.is_ok()) + usize::from(second_result.is_ok()),
        1
    );
    let store = Store::open(&path).unwrap();
    let current = store.skill("skill-1").unwrap().unwrap().current_version_id;
    assert!(current == "version-2" || current == "version-3");
    assert_eq!(
        store
            .skill_versions("skill-1")
            .unwrap()
            .iter()
            .filter(|version| version.status == SkillVersionStatus::Accepted)
            .count(),
        1
    );
    assert_eq!(store.skill_decisions("skill-1").unwrap().len(), 1);
}
