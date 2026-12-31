use sintera_domain::{
    DomainResult, OffsetDateTime, SkillBenchmark, SkillEvaluation, SkillOptimizerIdentity,
    SkillVersion,
};

#[derive(Debug, Clone)]
pub struct SkillEvaluationRequest {
    pub baseline: Option<SkillVersion>,
    pub candidate: SkillVersion,
    pub benchmark: SkillBenchmark,
    pub training_bundle_hash: String,
    pub optimizer: SkillOptimizerIdentity,
    pub evaluated_at: OffsetDateTime,
}

/// Independently recompute skill scores and gates; optimizer-reported metrics are not accepted here.
pub fn evaluate_skill(request: SkillEvaluationRequest) -> DomainResult<SkillEvaluation> {
    SkillEvaluation::new(
        request.baseline.as_ref(),
        &request.candidate,
        request.benchmark,
        request.training_bundle_hash,
        request.optimizer,
        request.evaluated_at,
    )
}
