//! Domain entities, deterministic state transitions, graph validation, stable error codes,
//! and canonical event hashing. This crate imports no other Sintera crate.

mod error;
mod event;
mod graph;
mod model;

pub use error::{DomainError, DomainResult, ErrorCode};
pub use event::{Event, NewEvent};
pub use graph::{TaskGraph, WaitReason};
pub use model::{
    AgentSession, AgentSessionState, Lease, LeaseReleaseReason, Run, RunState, SCHEMA_VERSION,
    Task, TaskRole, TaskState,
};
pub use time::OffsetDateTime;
