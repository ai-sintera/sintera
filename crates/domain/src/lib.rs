//! Domain entities, deterministic state transitions, graph validation, stable error codes,
//! and canonical event hashing. This crate imports no other Sintera crate.

mod error;
mod event;
mod graph;
mod model;
mod skill;

pub use error::{DomainError, DomainResult, ErrorCode};
pub use event::{Event, NewEvent};
pub use graph::{TaskGraph, WaitReason};
pub use model::{
    AgentSession, AgentSessionState, Lease, LeaseReleaseReason, Run, RunState, SCHEMA_VERSION,
    Task, TaskRole, TaskState,
};
pub use skill::{
    Experiment, ExperimentState, HeldOutSplit, Skill, SkillBenchmark, SkillCase, SkillDecision,
    SkillDecisionKind, SkillEvaluation, SkillEvaluatorIdentity, SkillManifest,
    SkillOptimizerIdentity, SkillVersion, SkillVersionStatus, TrainingSplit,
    skill_evaluator_identity,
};
pub use time::OffsetDateTime;
