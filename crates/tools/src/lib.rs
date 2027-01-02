//! Policy-controlled native coding tools and external actions.
//!
//! Every action enters through [`ToolGateway`]. The registry and schemas are descriptive only;
//! canonical policy, approval, worktree, process, network, and audit checks remain mandatory.

mod audit;
mod contracts;
mod error;
mod filesystem;
mod gateway;
mod path;
mod process;
mod registry;

pub use audit::{AuditSink, MemoryAudit};
pub use contracts::{
    ApprovalDecision, ApprovalGrant, PolicyDecision, PolicyEffect, SideEffect,
    TOOL_CONTRACT_VERSION, TOOL_NAMES, ToolArtifact, ToolCall, ToolResult, ToolResultStatus,
    ToolSchema,
};
pub use error::{ToolError, ToolResult as ToolGatewayResult};
pub use gateway::{RetryPolicy, ToolGateway};
pub use process::{FixedCommandFailure, FixedCommandOutput, execute_evaluator_command};
pub use registry::NativeToolRegistry;
pub use sintera_providers::CancellationToken;
