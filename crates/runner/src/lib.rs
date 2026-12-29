//! Local execution, process lifetime, heartbeats, and canonical trajectory capture.

mod execution;
mod redaction;
mod trajectory;

pub use execution::{ExecutionOutcome, LocalExecutionConfig, execute_deterministic, execute_local};
pub use redaction::Redactor;
pub use trajectory::{
    CanonicalTrajectory, Redaction, TrajectoryArtifact, TrajectoryMessage, TrajectoryRole,
};
