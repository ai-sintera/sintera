use std::io::Read;
use std::time::Duration;

use reqwest::blocking::{Client, Response};
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde_json::Value;
use sintera_model_gateway::{
    ErrorCode, ModelError, OPENAI_ENDPOINT, ProviderError, TransmissionPhase,
};

#[derive(Clone)]
pub(crate) struct HttpRequest {
    pub(crate) endpoint: &'static str,
    pub(crate) authorization: String,
    pub(crate) body: Value,
    pub(crate) timeout: Duration,
}

impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HttpRequest")
            .field("endpoint", &self.endpoint)
            .field("authorization", &"[REDACTED:provider-credential]")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TransportError {
    pub(crate) code: ErrorCode,
    pub(crate) phase: TransmissionPhase,
}

impl TransportError {
    pub(crate) const fn new(code: ErrorCode, phase: TransmissionPhase) -> Self {
        Self { code, phase }
    }

    pub(crate) fn into_provider_error(self, message: &'static str) -> ProviderError {
        ProviderError::new(ModelError::new(self.code, message), self.phase)
    }
}

pub(crate) trait Transport: Send + Sync {
    fn send(&self, request: HttpRequest) -> Result<Box<dyn Read>, TransportError>;
}

#[derive(Debug, Clone)]
pub(crate) struct ReqwestTransport {
    client: Client,
}

impl ReqwestTransport {
    pub(crate) fn new() -> Result<Self, ProviderError> {
        let client = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("sintera/0.1")
            .build()
            .map_err(|_| {
                ProviderError::before_transmission(ModelError::new(
                    ErrorCode::ExecutionFailed,
                    "fixed-origin HTTPS client could not be initialized",
                ))
            })?;
        Ok(Self { client })
    }
}

impl Transport for ReqwestTransport {
    fn send(&self, request: HttpRequest) -> Result<Box<dyn Read>, TransportError> {
        if request.endpoint != OPENAI_ENDPOINT {
            return Err(TransportError::new(
                ErrorCode::NetworkDenied,
                TransmissionPhase::BeforeTransmission,
            ));
        }
        let response = self
            .client
            .post(request.endpoint)
            .header(AUTHORIZATION, request.authorization)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "text/event-stream")
            .timeout(request.timeout)
            .json(&request.body)
            .send()
            .map_err(|error| {
                let code = if error.is_timeout() {
                    ErrorCode::Timeout
                } else {
                    ErrorCode::ExecutionFailed
                };
                let phase = if error.is_connect() {
                    TransmissionPhase::BeforeTransmission
                } else {
                    TransmissionPhase::Ambiguous
                };
                TransportError::new(code, phase)
            })?;
        if !response.status().is_success() {
            return Err(TransportError::new(
                ErrorCode::ExecutionFailed,
                TransmissionPhase::Ambiguous,
            ));
        }
        Ok(Box::new(ResponseReader(response)))
    }
}

struct ResponseReader(Response);

impl Read for ResponseReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buffer)
    }
}
