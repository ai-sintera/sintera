//! Versioned provider boundaries for Sintera local execution.

mod contract;
mod deterministic;
mod process;
mod sandbox;

pub use contract::{
    ProviderMessage, ProviderMessageRole, ProviderRequest, ProviderResponse, ProviderReview,
    ProviderWrite, ReviewDecision,
};
pub use deterministic::DeterministicProvider;
pub use process::{
    BoundedCommand, BoundedCommandOutput, CancellationToken, ProcessProvider, ProcessTermination,
};

use std::path::Path;

use sintera_domain::DomainResult;

pub trait Provider: Send + Sync {
    fn name(&self) -> &str;
    fn model(&self) -> &str;
    fn execute(&self, request: &ProviderRequest, worktree: &Path)
    -> DomainResult<ProviderResponse>;
}
