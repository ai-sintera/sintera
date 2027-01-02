//! Domain entities, deterministic state transitions, graph validation, stable error codes,
//! and canonical event hashing. This crate imports no other Sintera crate.

mod contract;
mod error;
mod event;
mod execution;
mod graph;
mod model;
mod skill;

pub use contract::{canonical_hash, hex, require_lowercase_hex, verify_canonical_hash};
pub use error::{DomainError, DomainResult, ErrorCode};
pub use event::{Event, NewEvent};
pub use execution::{
    ApprovalPolicy, CommandPolicy, EXECUTION_CONTRACT_VERSION, ExecutionPolicy, FilesystemPolicy,
    NetworkDefault, NetworkPolicy, REVIEWED_PROVIDER_ORIGIN, ResourceLimits, RetentionPolicy,
};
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
