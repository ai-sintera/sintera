use std::time::Instant;

use serde::{Deserialize, Serialize};
use sintera_domain::OffsetDateTime;

use crate::{
    DisclosureGrant, ErrorCode, ExecutionPolicy, GatewayResult, ModelError, ModelEvent,
    ModelRequest, ModelResult, ModelUsage, ProviderError, ProviderProfile, RunConfiguration,
    StreamNormalizer, TransmissionPhase, UsageStatus, enforce_disclosure, preflight_schema,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_pre_transmission_retries: u8,
}

impl RetryPolicy {
    pub const fn none() -> Self {
        Self {
            max_pre_transmission_retries: 0,
        }
    }
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_pre_transmission_retries: 2,
        }
    }
}

/// Provider adapters emit only canonical transient events; they never execute proposed tool calls.
pub trait ModelProvider: Send + Sync {
    fn profile(&self) -> &ProviderProfile;

    fn stream(
        &self,
        request: &ModelRequest,
        sink: &mut dyn FnMut(ModelEvent) -> GatewayResult<()>,
    ) -> Result<(), ProviderError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAttemptOutcome {
    Completed,
    Failed,
    Unresolved,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelAttemptRecord {
    pub request_id: String,
    pub provider: String,
    pub model: String,
    pub attempt: u64,
    pub outcome: ModelAttemptOutcome,
    pub usage: ModelUsage,
    pub latency_ms: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub finished_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetSnapshot {
    pub provider_calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub elapsed_seconds: u64,
    pub cost_micro_usd: u64,
    pub cost_status: UsageStatus,
}

pub struct ModelGateway {
    provider: Box<dyn ModelProvider>,
    configuration: RunConfiguration,
    grant: DisclosureGrant,
    policy: ExecutionPolicy,
    retry: RetryPolicy,
    attempts: Vec<ModelAttemptRecord>,
    budget: BudgetSnapshot,
    run_started: Instant,
    blocked: bool,
}

impl std::fmt::Debug for ModelGateway {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ModelGateway")
            .field("profile_id", &self.provider.profile().id)
            .field("run_id", &self.configuration.run_id)
            .field("budget", &self.budget)
            .finish_non_exhaustive()
    }
}

impl ModelGateway {
    pub fn new(
        provider: Box<dyn ModelProvider>,
        configuration: RunConfiguration,
        grant: DisclosureGrant,
        policy: ExecutionPolicy,
        retry: RetryPolicy,
    ) -> GatewayResult<Self> {
        let profile = provider.profile();
        profile.validate()?;
        configuration.validate()?;
        grant.validate()?;
        policy.validate()?;
        if configuration.provider_profile_id != profile.id
            || configuration.provider_profile_hash != profile.content_hash
            || configuration.execution_policy_hash != policy.content_hash
            || configuration.disclosure_grant_hash != grant.content_hash
        {
            return Err(ModelError::validation(
                "run configuration does not match the selected profile, policy, and disclosure grant",
            ));
        }
        if grant.is_expired(OffsetDateTime::now_utc()) {
            return Err(ModelError::new(
                ErrorCode::DisclosureDenied,
                "disclosure grant is expired",
            ));
        }
        let capabilities = &profile.capabilities;
        if !capabilities.streaming
            || !capabilities.structured_output
            || !capabilities.native_tool_calling
        {
            return Err(ModelError::new(
                ErrorCode::CapabilityUnsupported,
                "real execution requires streaming, structured output, and native tool calling",
            ));
        }
        if configuration.budgets.max_cost_micro_usd.is_some() && profile.price.is_none() {
            return Err(ModelError::validation(
                "a monetary cap requires a complete pinned price profile",
            ));
        }
        if retry.max_pre_transmission_retries > 3 {
            return Err(ModelError::validation(
                "pre-transmission retry policy exceeds its maximum of three",
            ));
        }
        Ok(Self {
            provider,
            configuration,
            grant,
            policy,
            retry,
            attempts: Vec::new(),
            budget: BudgetSnapshot {
                provider_calls: 0,
                input_tokens: 0,
                output_tokens: 0,
                elapsed_seconds: 0,
                cost_micro_usd: 0,
                cost_status: UsageStatus::Unknown,
            },
            run_started: Instant::now(),
            blocked: false,
        })
    }

    pub fn profile(&self) -> &ProviderProfile {
        self.provider.profile()
    }

    pub fn attempts(&self) -> &[ModelAttemptRecord] {
        &self.attempts
    }

    pub const fn budget(&self) -> &BudgetSnapshot {
        &self.budget
    }

    /// Remaining admitted wall-clock budget, including work done before the iterative runner started.
    pub fn remaining_time_budget(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.configuration.budgets.max_elapsed_seconds)
            .saturating_sub(self.run_started.elapsed())
    }

    pub fn call(&mut self, request: ModelRequest) -> GatewayResult<ModelResult> {
        self.call_with_events(request, |_| {})
    }

    pub fn call_with_events(
        &mut self,
        request: ModelRequest,
        mut observer: impl FnMut(&ModelEvent),
    ) -> GatewayResult<ModelResult> {
        self.validate_request(&request)?;
        let mut retries = 0_u8;
        loop {
            self.reserve_attempt(&request)?;
            self.budget.provider_calls += 1;
            let started_at = OffsetDateTime::now_utc();
            let started = Instant::now();
            let mut normalizer = StreamNormalizer::new();
            let mut events = Vec::new();
            let provider_result = self.provider.stream(&request, &mut |event| {
                normalizer.push(&request, event.clone())?;
                events.push(event);
                Ok(())
            });
            let latency = started.elapsed();
            let finished_at = OffsetDateTime::now_utc();
            let latency_ms = u64::try_from(latency.as_millis()).unwrap_or(u64::MAX);
            match provider_result {
                Err(error) => {
                    let phase = if !events.is_empty() {
                        TransmissionPhase::Ambiguous
                    } else {
                        error.phase
                    };
                    let outcome = if phase == TransmissionPhase::Ambiguous {
                        self.blocked = true;
                        ModelAttemptOutcome::Unresolved
                    } else {
                        ModelAttemptOutcome::Failed
                    };
                    self.record_attempt(
                        &request,
                        retries,
                        started_at,
                        finished_at,
                        latency_ms,
                        outcome,
                        unknown_usage(
                            self.profile().price.is_some(),
                            "provider attempt did not return reliable usage",
                        ),
                    );
                    if phase == TransmissionPhase::BeforeTransmission
                        && retries < self.retry.max_pre_transmission_retries
                    {
                        retries += 1;
                        continue;
                    }
                    return Err(error.error);
                }
                Ok(()) => {
                    let result = normalizer.finish(
                        &request,
                        self.profile(),
                        started_at,
                        finished_at,
                        latency_ms,
                    );
                    match result {
                        Ok(result) => {
                            if let Err(error) = self.reconcile_success(&result) {
                                self.record_attempt(
                                    &request,
                                    retries,
                                    started_at,
                                    finished_at,
                                    latency_ms,
                                    ModelAttemptOutcome::Failed,
                                    result.usage.clone(),
                                );
                                return Err(error);
                            }
                            self.record_attempt(
                                &request,
                                retries,
                                started_at,
                                finished_at,
                                latency_ms,
                                ModelAttemptOutcome::Completed,
                                result.usage.clone(),
                            );
                            // Observers receive events only after a complete canonical result and
                            // budget reconciliation. Provisional/failed streams cannot reach logs.
                            for event in &events {
                                observer(event);
                            }
                            return Ok(result);
                        }
                        Err(error) => {
                            self.blocked = true;
                            self.record_attempt(
                                &request,
                                retries,
                                started_at,
                                finished_at,
                                latency_ms,
                                ModelAttemptOutcome::Failed,
                                unknown_usage(
                                    self.profile().price.is_some(),
                                    "provider stream failed canonical validation",
                                ),
                            );
                            return Err(error);
                        }
                    }
                }
            }
        }
    }

    fn validate_request(&self, request: &ModelRequest) -> GatewayResult<()> {
        if self.blocked {
            return Err(ModelError::new(
                ErrorCode::RecoveryUnresolved,
                "a prior ambiguous, unknown-usage, or overrun attempt blocks new provider calls",
            ));
        }
        request.validate()?;
        if request
            .attempt
            .checked_add(u64::from(self.retry.max_pre_transmission_retries))
            .is_none()
        {
            return Err(ModelError::validation(
                "model attempt plus the bounded retry policy overflows the identity range",
            ));
        }
        if request.run_id != self.configuration.run_id
            || request.provider_profile_hash != self.profile().content_hash
            || request.model != self.profile().model
            || request.disclosure_grant_hash != self.grant.content_hash
            || request.policy_hash != self.policy.content_hash
        {
            return Err(ModelError::validation(
                "model request does not match its admitted run identities",
            ));
        }
        enforce_disclosure(request, &self.grant, &self.policy)?;
        for tool in &request.tools {
            preflight_schema(&tool.input_schema)?;
        }
        if let Some(output) = &request.structured_output {
            preflight_schema(&output.schema)?;
        }
        let estimated_input = estimated_input_tokens(request)?;
        if estimated_input > self.profile().max_context_tokens
            || request.max_output_tokens > self.profile().max_output_tokens
        {
            return Err(ModelError::new(
                ErrorCode::CapabilityUnsupported,
                "model request exceeds the pinned context or output capability",
            ));
        }
        Ok(())
    }

    fn reserve_attempt(&self, request: &ModelRequest) -> GatewayResult<()> {
        let limits = &self.configuration.budgets;
        let elapsed = self.run_started.elapsed();
        self.ensure_time_remaining()?;
        let estimated_input = estimated_input_tokens(request)?;
        let maximum_ms = u128::from(limits.max_elapsed_seconds) * 1000;
        let elapsed_ms = elapsed.as_millis();
        if elapsed_ms >= maximum_ms
            || u128::from(request.timeout_ms) > maximum_ms.saturating_sub(elapsed_ms)
        {
            return Err(ModelError::new(
                ErrorCode::BudgetExhausted,
                "remaining run-time budget cannot contain the requested attempt timeout",
            ));
        }
        if self.budget.provider_calls >= limits.max_provider_calls
            || self.budget.input_tokens.saturating_add(estimated_input) > limits.max_input_tokens
            || self
                .budget
                .output_tokens
                .saturating_add(request.max_output_tokens)
                > limits.max_output_tokens
            || elapsed.as_secs() >= limits.max_elapsed_seconds
        {
            return Err(ModelError::new(
                ErrorCode::BudgetExhausted,
                "provider call, input-token, output-token, or time budget is exhausted",
            ));
        }
        if let Some(max_cost) = limits.max_cost_micro_usd {
            let price = self.profile().price.as_ref().ok_or_else(|| {
                ModelError::new(
                    ErrorCode::BudgetExhausted,
                    "monetary budget has no usable price profile",
                )
            })?;
            let reservation = priced_cost(estimated_input, request.max_output_tokens, price)?;
            if self.budget.cost_micro_usd.saturating_add(reservation) > max_cost {
                return Err(ModelError::new(
                    ErrorCode::BudgetExhausted,
                    "monetary budget cannot reserve the worst-case provider request",
                ));
            }
        }
        Ok(())
    }

    fn reconcile_success(&mut self, result: &ModelResult) -> GatewayResult<()> {
        self.ensure_time_remaining()?;
        let limits = &self.configuration.budgets;
        if result.usage.status != UsageStatus::Complete {
            self.blocked = true;
            if limits.max_cost_micro_usd.is_some() {
                return Err(ModelError::new(
                    ErrorCode::BudgetExhausted,
                    "monetary-cap execution cannot continue with unknown provider usage or cost",
                ));
            }
        }
        let input = result.usage.input_tokens.unwrap_or(0);
        let output = result.usage.output_tokens.unwrap_or(0);
        self.budget.input_tokens = self.budget.input_tokens.saturating_add(input);
        self.budget.output_tokens = self.budget.output_tokens.saturating_add(output);
        self.budget.cost_status = if result.usage.cost_micro_usd.is_some() {
            UsageStatus::Complete
        } else {
            UsageStatus::Unknown
        };
        if let Some(cost) = result.usage.cost_micro_usd {
            self.budget.cost_micro_usd = self.budget.cost_micro_usd.saturating_add(cost);
        }
        if self.budget.input_tokens > limits.max_input_tokens
            || self.budget.output_tokens > limits.max_output_tokens
            || limits
                .max_cost_micro_usd
                .is_some_and(|maximum| self.budget.cost_micro_usd > maximum)
        {
            self.blocked = true;
            return Err(ModelError::new(
                ErrorCode::BudgetExhausted,
                "actual provider usage exceeded a declared budget; no further calls are allowed",
            ));
        }
        Ok(())
    }

    fn ensure_time_remaining(&self) -> GatewayResult<()> {
        if self.run_started.elapsed().as_secs() >= self.configuration.budgets.max_elapsed_seconds {
            return Err(ModelError::new(
                ErrorCode::Timeout,
                "run elapsed-time budget is exhausted",
            ));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn record_attempt(
        &mut self,
        request: &ModelRequest,
        retry_offset: u8,
        started_at: OffsetDateTime,
        finished_at: OffsetDateTime,
        latency_ms: u64,
        outcome: ModelAttemptOutcome,
        usage: ModelUsage,
    ) {
        self.budget.elapsed_seconds = self.run_started.elapsed().as_secs();
        self.attempts.push(ModelAttemptRecord {
            request_id: request.request_id.clone(),
            provider: self.profile().provider.clone(),
            model: self.profile().model.clone(),
            attempt: request.attempt + u64::from(retry_offset),
            outcome,
            usage,
            latency_ms,
            started_at,
            finished_at,
        });
    }
}

fn estimated_input_tokens(request: &ModelRequest) -> GatewayResult<u64> {
    let bytes = serde_json::to_vec(&(&request.input, &request.tools, &request.structured_output))
        .map_err(|_| ModelError::validation("model input cannot be bounded"))?
        .len();
    u64::try_from(bytes).map_err(|_| ModelError::validation("model input size is unsupported"))
}

fn priced_cost(input: u64, output: u64, price: &crate::PriceProfile) -> GatewayResult<u64> {
    let numerator = (u128::from(input) * u128::from(price.input_micro_usd_per_million))
        .checked_add(u128::from(output) * u128::from(price.output_micro_usd_per_million))
        .ok_or_else(|| ModelError::validation("cost reservation overflow"))?;
    u64::try_from(numerator.div_ceil(1_000_000))
        .map_err(|_| ModelError::validation("cost reservation exceeds the accounting range"))
}

fn unknown_usage(priced: bool, reason: &str) -> ModelUsage {
    ModelUsage {
        status: UsageStatus::Unknown,
        input_tokens: None,
        output_tokens: None,
        cost_micro_usd: None,
        currency: priced.then(|| "USD".to_owned()),
        unknown_reason: Some(reason.to_owned()),
    }
}
