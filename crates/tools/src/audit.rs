use std::sync::Mutex;

use sintera_domain::{DomainError, DomainResult, ErrorCode, Event, NewEvent};

/// Append-only run-event boundary. Real composition supplies its durable control-plane sink;
/// the native crate never writes storage directly.
pub trait AuditSink: Send + Sync {
    fn record(&self, event: NewEvent) -> DomainResult<Event>;
}

#[derive(Debug, Default)]
pub struct MemoryAudit {
    events: Mutex<Vec<Event>>,
}

impl MemoryAudit {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> Vec<Event> {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl AuditSink for MemoryAudit {
    fn record(&self, event: NewEvent) -> DomainResult<Event> {
        let mut events = self.events.lock().map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "in-memory audit lock is poisoned",
            )
        })?;
        let sequence = (events.len() + 1) as u64;
        let previous_hash = events.last().map(|event| event.event_hash.clone());
        let event = Event::seal(event, sequence, previous_hash)?;
        events.push(event.clone());
        Ok(event)
    }
}
