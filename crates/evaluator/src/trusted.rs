use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_domain::{
    CommandPolicy, DomainError, DomainResult, ErrorCode, ExecutionPolicy, OffsetDateTime, Run,
    RunState,
};
use sintera_providers::ProcessTermination;
use sintera_tools::{CancellationToken, execute_evaluator_command};
use sintera_worktree::WorktreeManager;

use crate::model::{
    ArtifactHash, ReviewDecision, canonical_hash, encode_hex, validate_hex, validate_relative_path,
};
use crate::real::{
    CandidateRecordV2, CandidateVerificationState, CheckReferenceV2, CheckStatusV2,
    EvidenceBundleV2, EvidenceUsageV2, ReviewRecordV2, TrajectoryReferenceV2,
};
use crate::{recovery_references, validated_artifact_root};

const MAX_PACK_BYTES: u64 = 1024 * 1024;
const MAX_SOURCE_BYTES: u64 = 1024 * 1024;
const MAX_TOTAL_SOURCE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_EXECUTABLE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_RESULT_BYTES: u64 = 1024 * 1024;
const MAX_ARTIFACT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_DIAGNOSTIC_BYTES: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluatorSourceHash {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    Rust,
    Node,
}

impl ProjectKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Node => "node",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EvaluatorCheckKind {
    Test,
    Lint,
    Typecheck,
    Build,
}

impl EvaluatorCheckKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::Lint => "lint",
            Self::Typecheck => "typecheck",
            Self::Build => "build",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedEvaluatorCheck {
    pub id: String,
    pub kind: EvaluatorCheckKind,
    pub executable: String,
    pub executable_sha256: String,
    pub fixed_arguments: Vec<String>,
    pub working_directory: String,
    pub environment: BTreeMap<String, String>,
    pub timeout_seconds: u64,
    pub max_output_bytes: u64,
    pub network: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedEvaluatorPack {
    pub schema_version: String,
    pub id: String,
    pub version: String,
    pub project_kind: ProjectKind,
    pub source_hashes: Vec<EvaluatorSourceHash>,
    pub checks: Vec<TrustedEvaluatorCheck>,
    pub capabilities: Vec<String>,
    pub content_hash: String,
    /// Runtime-only provenance. It is never serialized into the versioned contract or its hash.
    #[serde(skip)]
    source_root: Option<PathBuf>,
}

impl TrustedEvaluatorPack {
    pub fn load(path: impl AsRef<Path>) -> DomainResult<Self> {
        let path = absolute_path(path.as_ref())?;
        reject_symlink(&path, "evaluator pack")?;
        let canonical = path.canonicalize().map_err(|_| {
            DomainError::new(ErrorCode::NotFound, "trusted evaluator pack is unavailable")
        })?;
        if canonical != path || !canonical.is_file() {
            return Err(policy_denied(
                "trusted evaluator pack must be a canonical regular non-symlink file",
            ));
        }
        let bytes = read_bounded_file(&canonical, MAX_PACK_BYTES, "evaluator pack")?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| {
            DomainError::new(
                ErrorCode::ContractValidationFailed,
                "evaluator pack v2 is not valid JSON",
            )
        })?;
        if value.get("schema_version").and_then(Value::as_str) != Some("2.0") {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "real evaluator packs require exact schema version 2.0",
            ));
        }
        let mut pack: Self = serde_json::from_value(value).map_err(|_| {
            DomainError::new(
                ErrorCode::ContractValidationFailed,
                "evaluator pack v2 does not match its exact contract",
            )
        })?;
        let root = canonical.parent().ok_or_else(|| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "evaluator pack has no trusted root",
            )
        })?;
        pack.source_root = Some(root.to_path_buf());
        pack.validate()?;
        pack.verify_sources_and_executables()?;
        pack.verify_content_hash()?;
        Ok(pack)
    }

    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != "2.0" {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "real evaluator packs require exact schema version 2.0",
            ));
        }
        validate_identifier(&self.id, "EvaluatorPack.id")?;
        validate_version(&self.version)?;
        validate_hex(&self.content_hash, 64, "evaluator pack content_hash")?;
        if self.source_hashes.is_empty()
            || self.source_hashes.len() > 64
            || self.checks.is_empty()
            || self.checks.len() > 32
        {
            return Err(DomainError::validation(
                "evaluator pack source/check counts exceed their bounds",
            ));
        }
        let mut capabilities = BTreeSet::new();
        for capability in &self.capabilities {
            validate_identifier(capability, "EvaluatorPack.capabilities")?;
            if !capabilities.insert(capability.as_str()) {
                return Err(DomainError::validation(
                    "evaluator pack capabilities must be unique",
                ));
            }
        }
        if !capabilities.contains("linux") || !capabilities.contains(self.project_kind.as_str()) {
            return Err(policy_denied(
                "evaluator pack must declare linux and its exact project capability",
            ));
        }
        let mut sources = BTreeSet::new();
        for source in &self.source_hashes {
            validate_trusted_relative(&source.path)?;
            validate_hex(&source.sha256, 64, "evaluator source sha256")?;
            if !sources.insert(&source.path) {
                return Err(DomainError::validation(
                    "evaluator pack source paths must be unique",
                ));
            }
        }
        let mut check_ids = BTreeSet::new();
        for check in &self.checks {
            validate_identifier(&check.id, "EvaluatorPack.checks.id")?;
            if !check_ids.insert(&check.id) {
                return Err(DomainError::validation(
                    "evaluator pack check identities must be unique",
                ));
            }
            validate_hex(&check.executable_sha256, 64, "evaluator executable_sha256")?;
            if check.executable.len() > 4096
                || !check.executable.starts_with('/')
                || check.executable.contains(['\n', '\0'])
                || check.fixed_arguments.is_empty()
                || check.fixed_arguments.len() > 128
                || check.timeout_seconds == 0
                || check.max_output_bytes == 0
                || check.max_output_bytes > MAX_PACK_BYTES
                || check.network != "deny"
            {
                return Err(policy_denied(
                    "evaluator command, arguments, network, or resource bounds are invalid",
                ));
            }
            for argument in &check.fixed_arguments {
                if argument.is_empty() || argument.len() > 1024 || argument.contains('\0') {
                    return Err(DomainError::validation(
                        "evaluator fixed arguments are empty, oversized, or contain NUL",
                    ));
                }
            }
            validate_working_directory(&check.working_directory)?;
            validate_environment(&check.environment)?;
            let executable_name = Path::new(&check.executable)
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| policy_denied("evaluator executable name is invalid"))?;
            let allowed = match self.project_kind {
                ProjectKind::Rust => ["cargo", "rustc", "rustdoc", "cargo-clippy", "clippy-driver"]
                    .contains(&executable_name),
                ProjectKind::Node => {
                    ["node", "npm", "npm-cli.js", "npx", "npx-cli.js"].contains(&executable_name)
                }
            };
            if !allowed {
                return Err(policy_denied(
                    "evaluator executable is outside the fixed project-kind allowlist",
                ));
            }
        }
        Ok(())
    }

    pub fn reference(&self) -> (String, String, String) {
        (
            self.id.clone(),
            self.version.clone(),
            self.content_hash.clone(),
        )
    }

    fn verify_content_hash(&self) -> DomainResult<()> {
        let mut value = serde_json::to_value(self)
            .map_err(|_| DomainError::validation("evaluator pack cannot be serialized"))?;
        value
            .as_object_mut()
            .and_then(|object| object.remove("content_hash"))
            .ok_or_else(|| DomainError::validation("evaluator pack content_hash is missing"))?;
        let mut hasher = Sha256::new();
        hasher.update(
            serde_json::to_vec(&value)
                .map_err(|_| DomainError::validation("evaluator pack cannot be canonicalized"))?,
        );
        for source in &self.source_hashes {
            let bytes = self.read_source(source)?;
            hasher.update((bytes.len() as u64).to_be_bytes());
            hasher.update(bytes);
        }
        if encode_hex(&hasher.finalize()) != self.content_hash {
            return Err(DomainError::new(
                ErrorCode::ContractValidationFailed,
                "evaluator pack content hash does not match its manifest and sources",
            ));
        }
        Ok(())
    }

    fn verify_sources_and_executables(&self) -> DomainResult<()> {
        if self.source_root.is_none() {
            return Err(policy_denied(
                "real evaluator execution requires a pack loaded from a trusted source root",
            ));
        }
        let mut total = 0_u64;
        for source in &self.source_hashes {
            let bytes = self.read_source(source)?;
            total = total.saturating_add(bytes.len() as u64);
            if total > MAX_TOTAL_SOURCE_BYTES {
                return Err(policy_denied(
                    "evaluator source bytes exceed their total bound",
                ));
            }
            if encode_hex(&Sha256::digest(&bytes)) != source.sha256 {
                return Err(DomainError::new(
                    ErrorCode::ContractValidationFailed,
                    "evaluator source hash does not match trusted content",
                ));
            }
        }
        for check in &self.checks {
            let path = PathBuf::from(&check.executable);
            reject_symlink(&path, "evaluator executable")?;
            let canonical = path.canonicalize().map_err(|_| {
                DomainError::new(ErrorCode::NotFound, "evaluator executable is unavailable")
            })?;
            if canonical != path || !canonical.is_file() {
                return Err(policy_denied(
                    "evaluator executable must be a canonical regular non-symlink file",
                ));
            }
            let bytes =
                read_bounded_file(&canonical, MAX_EXECUTABLE_BYTES, "evaluator executable")?;
            if encode_hex(&Sha256::digest(bytes)) != check.executable_sha256 {
                return Err(policy_denied(
                    "evaluator executable content differs from its pinned hash",
                ));
            }
        }
        Ok(())
    }

    fn read_source(&self, source: &EvaluatorSourceHash) -> DomainResult<Vec<u8>> {
        let root = self.source_root.as_ref().ok_or_else(|| {
            DomainError::new(ErrorCode::PolicyDenied, "evaluator source root is absent")
        })?;
        let path = contained_regular_file(root, &source.path)?;
        read_bounded_file(&path, MAX_SOURCE_BYTES, "evaluator source")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandIdentity {
    pub executable: String,
    pub executable_sha256: String,
    pub arguments_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluatorResult {
    pub schema_version: String,
    pub id: String,
    pub run_id: String,
    pub candidate_revision: String,
    pub pack_id: String,
    pub pack_version: String,
    pub pack_content_hash: String,
    pub check_id: String,
    pub command_identity: CommandIdentity,
    pub status: CheckStatusV2,
    pub exit_code: Option<i32>,
    pub diagnostics: String,
    pub output_sha256: String,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub finished_at: OffsetDateTime,
    pub content_hash: String,
}

impl EvaluatorResult {
    pub fn seal(mut self) -> DomainResult<Self> {
        self.content_hash = canonical_hash(&self, "content_hash")?;
        self.validate_structure()?;
        Ok(self)
    }

    pub fn validate_structure(&self) -> DomainResult<()> {
        if self.schema_version != "1.0" {
            return Err(DomainError::new(
                ErrorCode::SchemaVersionUnsupported,
                "evaluator result requires exact schema version 1.0",
            ));
        }
        for value in [
            &self.id,
            &self.run_id,
            &self.pack_id,
            &self.pack_version,
            &self.check_id,
            &self.command_identity.executable,
        ] {
            if value.trim().is_empty() {
                return Err(DomainError::validation(
                    "evaluator result identities must be nonempty",
                ));
            }
        }
        validate_hex(&self.candidate_revision, 40, "result candidate_revision")?;
        for (field, value) in [
            ("pack_content_hash", &self.pack_content_hash),
            (
                "command executable_sha256",
                &self.command_identity.executable_sha256,
            ),
            (
                "command arguments_hash",
                &self.command_identity.arguments_hash,
            ),
            ("output_sha256", &self.output_sha256),
            ("content_hash", &self.content_hash),
        ] {
            validate_hex(value, 64, field)?;
        }
        if !self.command_identity.executable.starts_with('/')
            || self.diagnostics.len() > MAX_DIAGNOSTIC_BYTES
            || self.finished_at < self.started_at
        {
            return Err(DomainError::validation(
                "evaluator result command, diagnostics, or timestamps are invalid",
            ));
        }
        match self.status {
            CheckStatusV2::Passed if self.exit_code != Some(0) => {
                return Err(DomainError::validation(
                    "passed evaluator result requires exit code zero",
                ));
            }
            CheckStatusV2::Failed if self.exit_code == Some(0) => {
                return Err(DomainError::validation(
                    "failed evaluator result cannot have exit code zero",
                ));
            }
            CheckStatusV2::Denied | CheckStatusV2::Timeout | CheckStatusV2::Cancelled
                if self.exit_code.is_some() =>
            {
                return Err(DomainError::validation(
                    "denied, timeout, or cancelled evaluator result cannot report an exit code",
                ));
            }
            _ => {}
        }
        if canonical_hash(self, "content_hash")? != self.content_hash {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "evaluator result content hash does not match canonical redacted content",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct RealVerificationRequest {
    pub run: Run,
    pub worktree_path: PathBuf,
    pub artifact_root: PathBuf,
    pub packs: Vec<TrustedEvaluatorPack>,
    pub execution_policy: ExecutionPolicy,
    pub configuration_hash: String,
    pub provider_profile_hash: String,
    pub disclosure_grant_hash: String,
    pub candidate: CandidateRecordV2,
    pub review: ReviewRecordV2,
    pub trajectories: Vec<TrajectoryReferenceV2>,
    pub model_usage: EvidenceUsageV2,
    pub artifacts: Vec<ArtifactHash>,
    pub evaluated_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RealEvaluationReport {
    pub results: Vec<EvaluatorResult>,
}

pub trait RealVerificationEngine {
    fn evaluate(&self, request: &RealVerificationRequest) -> DomainResult<RealEvaluationReport>;
}

/// Secret values remain owned by this composition-provided sanitizer and are never evaluator inputs.
pub trait DiagnosticSanitizer {
    fn sanitize(&self, input: &str) -> String;
}

pub struct TrustedEvaluator<'a> {
    sanitizer: &'a dyn DiagnosticSanitizer,
    cancellation: CancellationToken,
}

impl<'a> TrustedEvaluator<'a> {
    pub fn new(sanitizer: &'a dyn DiagnosticSanitizer) -> Self {
        Self {
            sanitizer,
            cancellation: CancellationToken::new(),
        }
    }

    pub fn with_cancellation(mut self, cancellation: CancellationToken) -> Self {
        self.cancellation = cancellation;
        self
    }
}

impl RealVerificationEngine for TrustedEvaluator<'_> {
    fn evaluate(&self, request: &RealVerificationRequest) -> DomainResult<RealEvaluationReport> {
        validate_real_request(request)?;
        let mut results = Vec::new();
        for pack in &request.packs {
            for check in &pack.checks {
                let started_at = OffsetDateTime::now_utc().max(request.evaluated_at);
                let execution = self.execute_check(request, check);
                let finished_at = OffsetDateTime::now_utc().max(started_at);
                let output_sha256 = hash_process_output(&execution.stdout, &execution.stderr);
                let diagnostics = self.sanitized_diagnostics(
                    execution.reason,
                    &execution.stdout,
                    &execution.stderr,
                );
                results.push(
                    EvaluatorResult {
                        schema_version: "1.0".into(),
                        id: format!("evaluation-{}-{}", request.run.id, check.id),
                        run_id: request.run.id.clone(),
                        candidate_revision: request.run.candidate_revision.clone().unwrap(),
                        pack_id: pack.id.clone(),
                        pack_version: pack.version.clone(),
                        pack_content_hash: pack.content_hash.clone(),
                        check_id: check.id.clone(),
                        command_identity: command_identity(check)?,
                        status: execution.status,
                        exit_code: execution.exit_code,
                        diagnostics,
                        output_sha256,
                        started_at,
                        finished_at,
                        content_hash: String::new(),
                    }
                    .seal()?,
                );
            }
        }
        Ok(RealEvaluationReport { results })
    }
}

struct CheckExecution {
    status: CheckStatusV2,
    exit_code: Option<i32>,
    reason: &'static str,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl TrustedEvaluator<'_> {
    fn execute_check(
        &self,
        request: &RealVerificationRequest,
        check: &TrustedEvaluatorCheck,
    ) -> CheckExecution {
        let manager = match WorktreeManager::in_repository(&request.run.repository_path) {
            Ok(manager) => manager,
            Err(_) => return denied_execution("path_escape"),
        };
        let check_run_id = format!("{}-eval-{}", request.run.id, check.id);
        let worktree = match manager.create(
            &check_run_id,
            &request.run.candidate_revision.clone().unwrap(),
        ) {
            Ok(worktree) => worktree,
            Err(_) => return denied_execution("worktree_creation_denied"),
        };
        if worktree.head_revision().ok().as_deref() != request.run.candidate_revision.as_deref() {
            let _ = worktree.cleanup();
            return denied_execution("candidate_mismatch");
        }
        let mut command = CommandPolicy {
            id: check.id.clone(),
            executable: check.executable.clone(),
            executable_sha256: check.executable_sha256.clone(),
            fixed_arguments: check.fixed_arguments.clone(),
            argument_schema: json!({"type": "object", "additionalProperties": false}),
            environment: check.environment.clone(),
            timeout_seconds: check.timeout_seconds,
            max_output_bytes: check.max_output_bytes,
        };
        if command
            .environment
            .get("TMPDIR")
            .is_some_and(|path| path == "target")
        {
            let temporary = worktree.path().join("target");
            let Some(temporary) = temporary.to_str() else {
                let _ = worktree.cleanup();
                return denied_execution("path_escape");
            };
            command
                .environment
                .insert("TMPDIR".into(), temporary.to_owned());
        }
        let outcome = execute_evaluator_command(
            &worktree,
            &command,
            &check.working_directory,
            &request.execution_policy,
            &self.cancellation,
        );
        let cleanup_failed = worktree.cleanup().is_err();
        let mut execution = match outcome {
            Ok(output) => {
                let (status, exit_code, reason) =
                    if output.termination == ProcessTermination::OutputLimitExceeded {
                        (CheckStatusV2::Denied, None, "output_limit_exceeded")
                    } else if output.exit_code == Some(0) {
                        (CheckStatusV2::Passed, Some(0), "passed")
                    } else {
                        (CheckStatusV2::Failed, output.exit_code, "command_failed")
                    };
                CheckExecution {
                    status,
                    exit_code,
                    reason,
                    stdout: output.stdout,
                    stderr: output.stderr,
                }
            }
            Err(error) => {
                let status = match error.reason() {
                    "timeout" => CheckStatusV2::Timeout,
                    "cancelled" => CheckStatusV2::Cancelled,
                    _ => CheckStatusV2::Denied,
                };
                CheckExecution {
                    status,
                    exit_code: None,
                    reason: error.reason(),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                }
            }
        };
        if cleanup_failed {
            if execution.status == CheckStatusV2::Passed {
                execution.status = CheckStatusV2::Denied;
                execution.exit_code = None;
            }
            execution.reason = "worktree_cleanup_failed";
        }
        execution
    }

    fn sanitized_diagnostics(&self, reason: &str, stdout: &[u8], stderr: &[u8]) -> String {
        let mut diagnostics = format!("reason_code={reason}\n");
        if !stdout.is_empty() {
            diagnostics.push_str("stdout:\n");
            diagnostics.push_str(&String::from_utf8_lossy(stdout));
            diagnostics.push('\n');
        }
        if !stderr.is_empty() {
            diagnostics.push_str("stderr:\n");
            diagnostics.push_str(&String::from_utf8_lossy(stderr));
            diagnostics.push('\n');
        }
        let sanitized = self.sanitizer.sanitize(&diagnostics);
        let sanitized = sanitized
            .chars()
            .map(|character| {
                if character.is_control() && !matches!(character, '\n' | '\t') {
                    '\u{fffd}'
                } else {
                    character
                }
            })
            .collect::<String>();
        truncate_utf8(sanitized, MAX_DIAGNOSTIC_BYTES)
    }
}

fn denied_execution(reason: &'static str) -> CheckExecution {
    CheckExecution {
        status: CheckStatusV2::Denied,
        exit_code: None,
        reason,
        stdout: Vec::new(),
        stderr: Vec::new(),
    }
}

pub fn prepare_real_evidence(
    report: &RealEvaluationReport,
    request: &RealVerificationRequest,
    events: &[sintera_domain::Event],
) -> DomainResult<EvidenceBundleV2> {
    validate_real_request(request)?;
    let mut expected = BTreeMap::new();
    for pack in &request.packs {
        for check in &pack.checks {
            expected.insert(check.id.clone(), (pack, check));
        }
    }
    if report.results.len() != expected.len() {
        return Err(DomainError::new(
            ErrorCode::ContractValidationFailed,
            "real evaluation did not return exactly one result for every required check",
        ));
    }
    let candidate = request.run.candidate_revision.as_deref().unwrap();
    let mut seen = BTreeSet::new();
    for result in &report.results {
        result.validate_structure()?;
        if result.candidate_revision != candidate {
            return Err(DomainError::new(
                ErrorCode::CandidateRevisionMismatch,
                "evaluator result belongs to another candidate",
            ));
        }
        let Some((pack, check)) = expected.get(&result.check_id) else {
            return Err(DomainError::new(
                ErrorCode::ContractValidationFailed,
                "evaluator result names an unselected check",
            ));
        };
        if !seen.insert(&result.check_id)
            || result.run_id != request.run.id
            || result.pack_id != pack.id
            || result.pack_version != pack.version
            || result.pack_content_hash != pack.content_hash
            || result.command_identity != command_identity(check)?
        {
            return Err(DomainError::new(
                ErrorCode::ContractValidationFailed,
                "evaluator result pack, check, or command identity is substituted",
            ));
        }
    }

    let root = validated_artifact_root(&request.run, &request.artifact_root)?;
    let mut artifacts = request.artifacts.clone();
    verify_artifacts(&root, &artifacts)?;
    for result in &report.results {
        let name = format!("evaluation-{}.json", result.check_id);
        let bytes = serde_json::to_vec_pretty(result)
            .map_err(|_| DomainError::validation("evaluator result cannot be serialized"))?;
        write_immutable(&root, &name, &bytes)?;
        artifacts.push(ArtifactHash {
            path: name,
            sha256: encode_hex(&Sha256::digest(&bytes)),
        });
    }
    artifacts.sort_by(|left, right| left.path.cmp(&right.path));
    let all_checks_passed = report
        .results
        .iter()
        .all(|result| result.status == CheckStatusV2::Passed);
    let terminal_state = if all_checks_passed && request.review.decision == ReviewDecision::Approved
    {
        RunState::Completed
    } else {
        RunState::Failed
    };
    let mut candidate_record = request.candidate.clone();
    candidate_record.verification_state = match terminal_state {
        RunState::Completed => CandidateVerificationState::Verified,
        RunState::Failed if all_checks_passed => CandidateVerificationState::Rejected,
        _ => CandidateVerificationState::Failed,
    };
    let created_at = report
        .results
        .iter()
        .fold(request.evaluated_at, |latest, result| {
            latest.max(result.finished_at)
        });
    let evidence = EvidenceBundleV2 {
        schema_version: "2.0".into(),
        id: format!("evidence-{}", request.run.id),
        run_id: request.run.id.clone(),
        base_revision: request.run.base_revision.clone(),
        current_candidate: Some(candidate.to_owned()),
        terminal_state,
        configuration_hash: request.configuration_hash.clone(),
        provider_profile_hash: request.provider_profile_hash.clone(),
        policy_hash: request.execution_policy.content_hash.clone(),
        disclosure_grant_hash: request.disclosure_grant_hash.clone(),
        candidates: vec![candidate_record],
        checks: report
            .results
            .iter()
            .map(|result| CheckReferenceV2 {
                check_id: result.check_id.clone(),
                candidate_revision: result.candidate_revision.clone(),
                evaluator_result_hash: result.content_hash.clone(),
                status: result.status,
            })
            .collect(),
        reviews: vec![request.review.clone()],
        repair_decisions: Vec::new(),
        trajectories: request.trajectories.clone(),
        model_usage: request.model_usage.clone(),
        recovery_events: recovery_references(events, None),
        artifacts,
        known_limitations: vec![
            "Scoped trusted evaluator evidence; bounded repair and durable restart checkpoints remain issues #32 and #14".into(),
        ],
        created_at,
        content_hash: String::new(),
    }
    .seal()?;
    let bytes = serde_json::to_vec_pretty(&evidence)
        .map_err(|_| DomainError::validation("real evidence cannot be serialized"))?;
    write_immutable(&root, "evidence-v2.json", &bytes)?;
    Ok(evidence)
}

/// Verify a terminal event's embedded bundle, its immutable file, all result files, and artifacts.
pub fn verify_real_evidence(
    run: &Run,
    artifact_root: &Path,
    embedded: &EvidenceBundleV2,
    events: &[sintera_domain::Event],
    terminal_sequence: u64,
) -> DomainResult<Vec<EvaluatorResult>> {
    let root = validated_artifact_root(run, artifact_root)?;
    let bytes = read_artifact(&root, "evidence-v2.json", MAX_RESULT_BYTES)?;
    let persisted: EvidenceBundleV2 = serde_json::from_slice(&bytes).map_err(|_| {
        DomainError::new(
            ErrorCode::EvidenceImmutable,
            "real evidence file is malformed",
        )
    })?;
    if &persisted != embedded {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "real evidence file differs from the terminal event",
        ));
    }
    embedded.validate_structure()?;
    if embedded.run_id != run.id
        || embedded.base_revision != run.base_revision
        || embedded.current_candidate != run.candidate_revision
        || embedded.terminal_state != run.state
    {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "real evidence run, candidate, or terminal state does not match replay",
        ));
    }
    let expected_recovery = recovery_references(events, Some(terminal_sequence));
    if embedded.recovery_events != expected_recovery {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "real evidence recovery references do not match the event chain",
        ));
    }
    let mut results = Vec::new();
    for check in &embedded.checks {
        let name = format!("evaluation-{}.json", check.check_id);
        let result: EvaluatorResult =
            serde_json::from_slice(&read_artifact(&root, &name, MAX_RESULT_BYTES)?).map_err(
                |_| {
                    DomainError::new(
                        ErrorCode::EvidenceImmutable,
                        "evaluator result file is malformed",
                    )
                },
            )?;
        result.validate_structure()?;
        if result.run_id != run.id
            || result.check_id != check.check_id
            || result.candidate_revision != check.candidate_revision
            || result.status != check.status
            || result.content_hash != check.evaluator_result_hash
        {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "evaluator result identity differs from real evidence",
            ));
        }
        results.push(result);
    }
    verify_artifacts(&root, &embedded.artifacts)?;
    Ok(results)
}

fn validate_real_request(request: &RealVerificationRequest) -> DomainResult<()> {
    if request.run.state != RunState::Verifying {
        return Err(DomainError::new(
            ErrorCode::InvalidTransition,
            "real evaluation requires a verifying run",
        ));
    }
    let candidate = request
        .run
        .candidate_revision
        .as_deref()
        .ok_or_else(|| DomainError::validation("real evaluation requires a candidate"))?;
    if request.candidate.candidate_revision != candidate
        || request.candidate.verification_state != CandidateVerificationState::Verifying
        || request.review.candidate_revision != candidate
    {
        return Err(DomainError::new(
            ErrorCode::CandidateRevisionMismatch,
            "real evaluation candidate or review does not match the run",
        ));
    }
    request.review.verify_hash()?;
    for (field, value) in [
        ("configuration_hash", &request.configuration_hash),
        ("provider_profile_hash", &request.provider_profile_hash),
        ("disclosure_grant_hash", &request.disclosure_grant_hash),
    ] {
        validate_hex(value, 64, field)?;
    }
    request.execution_policy.validate()?;
    if request.execution_policy.network.allow_evaluators {
        return Err(policy_denied("evaluator network access is forbidden"));
    }
    let repository = request.run.repository_path.clone();
    let repository = Path::new(&repository).canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "real evaluation repository is unavailable",
        )
    })?;
    let worktree = request.worktree_path.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "real evaluation worktree is unavailable",
        )
    })?;
    let expected = repository
        .join(".sintera/worktrees")
        .join(&request.run.id)
        .canonicalize()
        .map_err(|_| {
            DomainError::new(ErrorCode::NotFound, "assigned run worktree is unavailable")
        })?;
    let recorded = request
        .run
        .worktree_path
        .as_deref()
        .map(Path::new)
        .map(Path::canonicalize)
        .transpose()
        .map_err(|_| DomainError::validation("run worktree cannot be canonicalized"))?
        .ok_or_else(|| DomainError::validation("run worktree is not recorded"))?;
    if worktree != expected || recorded != expected {
        return Err(policy_denied(
            "real evaluation worktree is not the canonical assigned worktree",
        ));
    }
    validated_artifact_root(&request.run, &request.artifact_root)?;
    if request.packs.is_empty() || request.packs.len() > 16 {
        return Err(DomainError::validation(
            "real evaluation requires between one and sixteen trusted packs",
        ));
    }
    let mut pack_identities = BTreeSet::new();
    let mut check_ids = BTreeSet::new();
    for pack in &request.packs {
        pack.validate()?;
        pack.verify_content_hash()?;
        pack.verify_sources_and_executables()?;
        if !pack_identities.insert((pack.id.clone(), pack.version.clone())) {
            return Err(DomainError::validation(
                "selected evaluator pack identities must be unique",
            ));
        }
        if pack
            .source_root
            .as_ref()
            .is_some_and(|root| root.starts_with(&repository))
        {
            return Err(policy_denied(
                "candidate-controlled evaluator source roots are forbidden",
            ));
        }
        for check in &pack.checks {
            if !check_ids.insert(&check.id) {
                return Err(DomainError::validation(
                    "selected evaluator check identities must be globally unique",
                ));
            }
            let executable = Path::new(&check.executable);
            if executable.starts_with(&repository) {
                return Err(policy_denied(
                    "candidate-repository executables are outside trusted evaluator authority",
                ));
            }
        }
    }
    Ok(())
}

fn command_identity(check: &TrustedEvaluatorCheck) -> DomainResult<CommandIdentity> {
    let arguments = serde_json::to_vec(&check.fixed_arguments)
        .map_err(|_| DomainError::validation("evaluator arguments cannot be serialized"))?;
    Ok(CommandIdentity {
        executable: check.executable.clone(),
        executable_sha256: check.executable_sha256.clone(),
        arguments_hash: encode_hex(&Sha256::digest(arguments)),
    })
}

fn hash_process_output(stdout: &[u8], stderr: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update((stdout.len() as u64).to_be_bytes());
    hasher.update(stdout);
    hasher.update((stderr.len() as u64).to_be_bytes());
    hasher.update(stderr);
    encode_hex(&hasher.finalize())
}

fn verify_artifacts(root: &Path, artifacts: &[ArtifactHash]) -> DomainResult<()> {
    let mut paths = BTreeSet::new();
    for artifact in artifacts {
        validate_relative_path(&artifact.path)?;
        validate_hex(&artifact.sha256, 64, "artifact sha256")?;
        if !paths.insert(&artifact.path) {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "real evidence artifact paths must be unique",
            ));
        }
        let bytes = read_artifact(root, &artifact.path, MAX_ARTIFACT_BYTES)?;
        if encode_hex(&Sha256::digest(bytes)) != artifact.sha256 {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "real evidence artifact hash does not match its content",
            ));
        }
    }
    Ok(())
}

fn read_artifact(root: &Path, relative: &str, maximum: u64) -> DomainResult<Vec<u8>> {
    validate_relative_path(relative)?;
    let path = contained_regular_file(root, relative)?;
    read_bounded_file(&path, maximum, "real evidence artifact")
}

fn write_immutable(root: &Path, name: &str, bytes: &[u8]) -> DomainResult<()> {
    validate_relative_path(name)?;
    let path = contained_write_target(root, name)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&path).map_err(|_| {
        DomainError::new(
            ErrorCode::EvidenceImmutable,
            "real evaluator artifact already exists or cannot be created safely",
        )
    })?;
    std::io::Write::write_all(&mut file, bytes).map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "real evaluator artifact write failed",
        )
    })?;
    file.sync_all().map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "real evaluator artifact sync failed",
        )
    })?;
    let mut permissions = file
        .metadata()
        .map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "real evaluator artifact metadata is unavailable",
            )
        })?
        .permissions();
    #[cfg(unix)]
    permissions.set_mode(0o400);
    #[cfg(not(unix))]
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions).map_err(|_| {
        DomainError::new(
            ErrorCode::ExecutionFailed,
            "real evaluator artifact could not be made read-only",
        )
    })?;
    fs::File::open(root)
        .and_then(|directory| directory.sync_all())
        .map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                "real evaluator artifact directory sync failed",
            )
        })?;
    Ok(())
}

fn contained_write_target(root: &Path, relative: &str) -> DomainResult<PathBuf> {
    let path = root.join(relative);
    let parent = path
        .parent()
        .ok_or_else(|| policy_denied("artifact has no parent"))?;
    if parent != root || fs::symlink_metadata(&path).is_ok() {
        return Err(policy_denied(
            "real evaluator artifacts use new root-local regular files only",
        ));
    }
    Ok(path)
}

fn contained_regular_file(root: &Path, relative: &str) -> DomainResult<PathBuf> {
    validate_trusted_relative(relative)?;
    let mut current = root.to_path_buf();
    for component in Path::new(relative).components() {
        let Component::Normal(name) = component else {
            return Err(policy_denied(
                "artifact path contains a non-normal component",
            ));
        };
        current.push(name);
        reject_symlink(&current, "contained artifact")?;
    }
    let canonical = current
        .canonicalize()
        .map_err(|_| DomainError::new(ErrorCode::NotFound, "contained artifact is unavailable"))?;
    let root = root.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "contained artifact root is unavailable",
        )
    })?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(policy_denied(
            "contained artifact must remain a regular file beneath its root",
        ));
    }
    #[cfg(unix)]
    if canonical
        .metadata()
        .map_err(|_| policy_denied("artifact metadata unavailable"))?
        .nlink()
        != 1
    {
        return Err(policy_denied("hard-linked evaluator artifacts are denied"));
    }
    Ok(canonical)
}

fn read_bounded_file(path: &Path, maximum: u64, field: &str) -> DomainResult<Vec<u8>> {
    let file = fs::File::open(path)
        .map_err(|_| DomainError::new(ErrorCode::NotFound, format!("{field} cannot be opened")))?;
    let mut bytes = Vec::new();
    file.take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| {
            DomainError::new(
                ErrorCode::ExecutionFailed,
                format!("{field} cannot be read"),
            )
        })?;
    if bytes.len() as u64 > maximum {
        return Err(policy_denied(format!("{field} exceeds its byte bound")));
    }
    Ok(bytes)
}

fn absolute_path(path: &Path) -> DomainResult<PathBuf> {
    if path.as_os_str().is_empty() || path.to_str().is_none() {
        return Err(policy_denied("trusted path must be nonempty UTF-8"));
    }
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .map_err(|_| policy_denied("current directory is unavailable"))
    }
}

fn reject_symlink(path: &Path, field: &str) -> DomainResult<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(policy_denied(format!("{field} must not be a symlink")))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(DomainError::new(
            ErrorCode::NotFound,
            format!("{field} is unavailable"),
        )),
        Err(_) => Err(policy_denied(format!("{field} metadata is unavailable"))),
    }
}

fn validate_trusted_relative(path: &str) -> DomainResult<()> {
    if path.is_empty()
        || path.len() > 512
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains(['\\', '\0'])
    {
        return Err(policy_denied(
            "trusted source path is absolute or malformed",
        ));
    }
    let components = path.split('/').collect::<Vec<_>>();
    if components.len() > 32
        || components.iter().any(|component| {
            component.is_empty()
                || matches!(*component, "." | "..")
                || component.eq_ignore_ascii_case(".git")
                || component.eq_ignore_ascii_case(".env")
                || component.to_ascii_lowercase().starts_with(".env.")
                || component.eq_ignore_ascii_case("credentials.json")
                || component.chars().any(char::is_control)
        })
    {
        return Err(policy_denied(
            "trusted source path contains traversal, links metadata, or an unsafe name",
        ));
    }
    Ok(())
}

fn validate_working_directory(path: &str) -> DomainResult<()> {
    if path == "." {
        return Ok(());
    }
    validate_trusted_relative(path)
}

fn validate_environment(environment: &BTreeMap<String, String>) -> DomainResult<()> {
    if environment.len() > 64 {
        return Err(policy_denied(
            "evaluator environment exceeds its entry bound",
        ));
    }
    for (name, value) in environment {
        let mut bytes = name.bytes();
        let valid_name = bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
            && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        let upper = name.to_ascii_uppercase();
        let sensitive = upper.starts_with("LD_")
            || upper.starts_with("DYLD_")
            || upper.starts_with("NPM_CONFIG_")
            || [
                "KEY",
                "TOKEN",
                "SECRET",
                "PASSWORD",
                "CREDENTIAL",
                "AUTHORIZATION",
                "COOKIE",
            ]
            .iter()
            .any(|fragment| upper.contains(fragment))
            || ["NODE_OPTIONS", "RUSTC", "RUSTC_WRAPPER", "RUSTDOC", "CARGO"]
                .contains(&upper.as_str());
        if !valid_name || value.len() > 1024 || value.contains('\0') || sensitive {
            return Err(policy_denied(
                "evaluator environment contains an invalid, credential, or loader-control entry",
            ));
        }
    }
    Ok(())
}

fn validate_identifier(value: &str, field: &str) -> DomainResult<()> {
    let mut bytes = value.bytes();
    if value.len() > 128
        || !bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        || !bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(DomainError::validation(format!(
            "{field} must match [a-z0-9][a-z0-9-]* and be bounded"
        )));
    }
    Ok(())
}

fn validate_version(version: &str) -> DomainResult<()> {
    let parts = version.split('.').collect::<Vec<_>>();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(DomainError::validation(
            "evaluator pack version must be a semantic three-part version",
        ));
    }
    Ok(())
}

fn truncate_utf8(mut value: String, maximum: usize) -> String {
    if value.len() <= maximum {
        return value;
    }
    let mut boundary = maximum;
    while !value.is_char_boundary(boundary) {
        boundary -= 1;
    }
    value.truncate(boundary);
    value
}

fn policy_denied(message: impl Into<String>) -> DomainError {
    DomainError::new(ErrorCode::PolicyDenied, message.into())
}
