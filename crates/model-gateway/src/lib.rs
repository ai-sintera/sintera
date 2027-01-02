//! Provider-neutral model contracts, admission, streaming normalization, and bounded execution.
//!
//! Coordinators depend on this crate rather than a concrete network provider. Provider credentials,
//! wire payloads, and endpoint selection remain behind the adapter boundary.

mod contracts;
mod disclosure;
mod error;
mod gateway;
mod schema;
mod stream;

pub use contracts::*;
pub use disclosure::enforce_disclosure;
pub use error::{ErrorCode, GatewayResult, ModelError, ProviderError, TransmissionPhase};
pub use gateway::{
    BudgetSnapshot, ModelAttemptOutcome, ModelAttemptRecord, ModelGateway, ModelProvider,
    RetryPolicy,
};
pub use schema::{preflight_schema, validate_instance};
pub(crate) use stream::StreamNormalizer;
