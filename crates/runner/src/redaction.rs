use sintera_domain::{DomainError, DomainResult};

use crate::trajectory::Redaction;

#[derive(Debug, Clone, Default)]
pub struct Redactor {
    secrets: Vec<(String, String)>,
}

impl Redactor {
    pub const fn new() -> Self {
        Self {
            secrets: Vec::new(),
        }
    }

    pub fn with_secret(
        mut self,
        rule: impl Into<String>,
        secret: impl Into<String>,
    ) -> DomainResult<Self> {
        let rule = rule.into();
        let secret = secret.into();
        if rule.is_empty()
            || !rule
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(DomainError::validation(
                "redaction rule must contain only lowercase letters, digits, and hyphens",
            ));
        }
        if secret.chars().count() < 4 {
            return Err(DomainError::validation(
                "secret values must contain at least four characters to avoid broad redaction",
            ));
        }
        self.secrets.push((rule, secret));
        Ok(self)
    }

    pub fn from_approved_environment() -> DomainResult<Self> {
        let mut redactor = Self::new();
        for (name, value) in std::env::vars() {
            if let Some(suffix) = name.strip_prefix("SINTERA_SECRET_") {
                let rule = suffix.to_ascii_lowercase().replace('_', "-");
                redactor = redactor.with_secret(rule, value)?;
            }
        }
        Ok(redactor)
    }

    pub fn redact(&self, input: &str) -> (String, Vec<Redaction>) {
        let mut output = input.to_owned();
        let mut records = Vec::new();
        for (rule, secret) in &self.secrets {
            let count = output.match_indices(secret).count();
            if count == 0 {
                continue;
            }
            let count = u64::try_from(count).unwrap_or(u64::MAX);
            output = output.replace(secret, &format!("[REDACTED:{rule}]"));
            records.push(Redaction {
                rule: rule.clone(),
                count,
            });
        }
        (output, records)
    }

    pub fn error(&self, error: DomainError) -> DomainError {
        let (message, _) = self.redact(error.message());
        DomainError::new(error.code(), message)
    }
}

pub fn merge_redactions(target: &mut Vec<Redaction>, additions: Vec<Redaction>) {
    for addition in additions {
        if let Some(existing) = target
            .iter_mut()
            .find(|record| record.rule == addition.rule)
        {
            existing.count += addition.count;
        } else {
            target.push(addition);
        }
    }
    target.sort_by(|left, right| left.rule.cmp(&right.rule));
}
