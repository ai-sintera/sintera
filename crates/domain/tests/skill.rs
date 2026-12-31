use std::time::Duration;

use sha2::{Digest, Sha256};

use sintera_domain::{
    ErrorCode, Experiment, HeldOutSplit, Skill, SkillBenchmark, SkillCase, SkillDecision,
    SkillEvaluation, SkillOptimizerIdentity, SkillVersion, SkillVersionStatus, TrainingSplit,
    skill_evaluator_identity,
};

fn at(seconds: u64) -> sintera_domain::OffsetDateTime {
    sintera_domain::OffsetDateTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn version(id: &str, content: &str, status: SkillVersionStatus) -> SkillVersion {
    SkillVersion::new(
        "skill-1",
        id,
        "0.1.0",
        content,
        (status != SkillVersionStatus::Accepted || id != "version-1")
            .then(|| "version-1".to_owned()),
        status,
        at(0),
    )
    .unwrap()
}

fn benchmark() -> SkillBenchmark {
    let mut benchmark = SkillBenchmark {
        schema_version: "1.0".to_owned(),
        benchmark_id: "benchmark-1".to_owned(),
        skill_id: "skill-1".to_owned(),
        baseline_version_id: "version-1".to_owned(),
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
                    forbidden_text: "skip checks".to_owned(),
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

fn evaluate(baseline: Option<&SkillVersion>, candidate: &SkillVersion) -> SkillEvaluation {
    SkillEvaluation::new(
        baseline,
        candidate,
        benchmark(),
        "1".repeat(64),
        SkillOptimizerIdentity {
            name: "fixture".to_owned(),
            version: "1.0.0".to_owned(),
            model: "deterministic".to_owned(),
            process_hash: "4".repeat(64),
        },
        at(1),
    )
    .unwrap()
}

#[test]
fn independent_gate_distinguishes_improvement_regression_tie_and_unchanged() {
    let baseline = version("version-1", "Run checks.", SkillVersionStatus::Accepted);
    let improved = version(
        "version-2",
        "Run checks and record exact output.",
        SkillVersionStatus::Candidate,
    );
    assert!(
        evaluate(Some(&baseline), &improved)
            .gate_failures
            .is_empty()
    );
    let regressed = version("version-3", "", SkillVersionStatus::Candidate);
    assert!(
        evaluate(Some(&baseline), &regressed)
            .gate_failures
            .contains(&"held_out_regression".to_owned())
    );
    let tied = version(
        "version-4",
        "Run checks and keep a record.",
        SkillVersionStatus::Candidate,
    );
    assert_eq!(
        evaluate(Some(&baseline), &tied).gate_failures,
        ["tied_held_out_score"]
    );
    let unchanged = version("version-5", "Run checks.", SkillVersionStatus::Candidate);
    assert!(
        evaluate(Some(&baseline), &unchanged)
            .gate_failures
            .contains(&"unchanged_candidate".to_owned())
    );
    let missing = evaluate(None, &improved);
    assert!(
        missing
            .gate_failures
            .contains(&"missing_baseline".to_owned())
    );
    assert!(SkillDecision::promoted("decision-1", "experiment-1", missing, at(2)).is_err());
}

#[test]
fn insufficient_held_out_and_training_regression_block_promotion() {
    let baseline = version(
        "version-1",
        "Run checks and record exact output.",
        SkillVersionStatus::Accepted,
    );
    let candidate = version(
        "version-2",
        "record exact output.",
        SkillVersionStatus::Candidate,
    );
    let evaluation = evaluate(Some(&baseline), &candidate);
    assert!(
        evaluation
            .gate_failures
            .contains(&"training_regression".to_owned())
    );

    let mut benchmark = benchmark();
    benchmark.held_out.minimum_cases = 3;
    benchmark.seal().unwrap();
    let improved = version(
        "version-3",
        "Run checks and record exact output.",
        SkillVersionStatus::Candidate,
    );
    let baseline = version("version-1", "Run checks.", SkillVersionStatus::Accepted);
    let evaluation = SkillEvaluation::new(
        Some(&baseline),
        &improved,
        benchmark,
        "1".repeat(64),
        SkillOptimizerIdentity {
            name: "fixture".to_owned(),
            version: "1.0.0".to_owned(),
            model: "deterministic".to_owned(),
            process_hash: "4".repeat(64),
        },
        at(1),
    )
    .unwrap();
    assert!(
        evaluation
            .gate_failures
            .contains(&"insufficient_held_out_data".to_owned())
    );
}

#[test]
fn immutable_hashes_and_schema_versions_are_verified() {
    let baseline = version("version-1", "Run checks.", SkillVersionStatus::Accepted);
    let candidate = version(
        "version-2",
        "Run checks and record exact output.",
        SkillVersionStatus::Candidate,
    );
    let mut changed = candidate.clone();
    changed.content.push_str(" Tampered.");
    assert_eq!(
        changed.validate().unwrap_err().code(),
        ErrorCode::EvidenceImmutable
    );

    let evaluation = evaluate(Some(&baseline), &candidate);
    let mut tampered = evaluation.clone();
    tampered.candidate_held_out_score = 0.0;
    assert_eq!(
        tampered.validate().unwrap_err().code(),
        ErrorCode::EvidenceImmutable
    );
    let mut unknown = evaluation.clone();
    unknown.schema_version = "2.0".to_owned();
    assert_eq!(
        unknown.validate().unwrap_err().code(),
        ErrorCode::SchemaVersionUnsupported
    );

    let decision =
        SkillDecision::promoted("decision-1", "experiment-1", evaluation, at(2)).unwrap();
    let mut document = serde_json::to_value(&decision).unwrap();
    document.as_object_mut().unwrap().remove("experiment_id");
    assert!(serde_json::from_value::<SkillDecision>(document).is_err());
    let mut tampered_decision = decision;
    tampered_decision.reason_code = "operator_override".to_owned();
    assert_eq!(
        tampered_decision.validate().unwrap_err().code(),
        ErrorCode::PromotionGateFailed
    );
}

#[test]
fn split_manifests_and_semver_labels_fail_closed_on_mismatch() {
    let mut tampered = benchmark();
    let stale_manifest = tampered.held_out.manifest_hash.clone();
    tampered.held_out.cases[1].required_text = "Run checks".to_owned();
    tampered.held_out.manifest_hash = stale_manifest;
    let mut value = serde_json::to_value(&tampered).unwrap();
    value.as_object_mut().unwrap().remove("content_hash");
    tampered.content_hash = format!("{:x}", Sha256::digest(serde_json::to_vec(&value).unwrap()));
    assert_eq!(
        tampered.validate().unwrap_err().code(),
        ErrorCode::EvidenceImmutable
    );

    let baseline = version("version-1", "Run checks.", SkillVersionStatus::Accepted);
    let candidate = version(
        "version-2",
        "Run checks and record exact output.",
        SkillVersionStatus::Candidate,
    );
    let error = SkillEvaluation::new(
        Some(&baseline),
        &candidate,
        benchmark(),
        "0".repeat(64),
        SkillOptimizerIdentity {
            name: "fixture".to_owned(),
            version: "1.0.0".to_owned(),
            model: "deterministic".to_owned(),
            process_hash: "4".repeat(64),
        },
        at(1),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PromotionGateFailed);

    let mut candidate = candidate;
    candidate.version = "0.2.0-alpha.1+build.5".to_owned();
    candidate.validate().unwrap();
    candidate.version = "0.2.0-alpha++build".to_owned();
    assert!(candidate.validate().is_err());
    candidate.version = "0.2.0-".to_owned();
    assert!(candidate.validate().is_err());
}

#[test]
fn skill_and_experiment_transitions_require_their_guards() {
    let mut baseline = version("version-1", "Run checks.", SkillVersionStatus::Accepted);
    assert_eq!(
        baseline
            .transition_to(SkillVersionStatus::Rejected)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidTransition
    );
    let mut experiment = Experiment::new(
        "experiment-1",
        "skill-1",
        "version-1",
        "1".repeat(64),
        "2".repeat(64),
        42,
        at(0),
    )
    .unwrap();
    assert_eq!(
        experiment
            .transition_to(sintera_domain::ExperimentState::Promoted)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidTransition
    );
    let skill = Skill::new("skill-1", "Fixture", "version-1", at(0)).unwrap();
    assert_eq!(skill.current_version_id, "version-1");
}
