//! Local execution, process lifetime, heartbeats, and canonical trajectory capture.

mod execution;
mod iterative;
mod redaction;
mod trajectory;

pub use execution::{ExecutionOutcome, LocalExecutionConfig, execute_deterministic, execute_local};
pub use iterative::{
    IterativeExecutionConfig, IterativeExecutionOutcome, IterativeLimits, execute_iterative,
};
pub use redaction::Redactor;
pub use trajectory::{
    CanonicalTrajectory, CanonicalTrajectoryV2, Redaction, TrajectoryArtifact, TrajectoryMessage,
    TrajectoryMessageV2, TrajectoryRole, TrajectoryRoundV2,
};
