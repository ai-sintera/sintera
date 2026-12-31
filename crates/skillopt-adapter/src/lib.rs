//! Versioned SkillOpt contracts and a bounded, isolated process adapter.

pub mod fixture;

use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sintera_domain::{
    DomainError, DomainResult, ErrorCode, OffsetDateTime, SkillOptimizerIdentity,
};
use sintera_providers::BoundedCommand;

const MAX_EXECUTABLE_BYTES: usize = 64 * 1024 * 1024;
const MAX_STDIN_BYTES: usize = 1024 * 1024;
const MAX_BUNDLE_FILES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillRef {
    pub id: String,
    pub version_id: String,
    pub content: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingBundleRef {
    pub path: String,
    pub sha256: String,
    pub trajectory_count: u64,
    pub manifest_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillOptLimits {
    pub max_input_bytes: u64,
    pub max_patch_bytes: u64,
    pub max_output_bytes: u64,
    pub timeout_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillOptInput {
    pub schema_version: String,
    pub experiment_id: String,
    pub baseline_version_id: String,
    pub skill: SkillRef,
    pub training_bundle: TrainingBundleRef,
    pub held_out_manifest_hash: String,
    pub seed: i64,
    pub limits: SkillOptLimits,
    pub output_path: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl SkillOptInput {
    pub fn from_json(input: &str) -> DomainResult<Self> {
        let value: Value = serde_json::from_str(input)
            .map_err(|_| DomainError::validation("SkillOpt input is not valid JSON"))?;
        require_version(&value, "SkillOpt input")?;
        let input: Self = serde_json::from_value(value).map_err(|_| {
            DomainError::validation("SkillOpt input does not match skillopt-input.v1")
        })?;
        input.validate()?;
        Ok(input)
    }

    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != "1.0" {
            return Err(schema_version_error("SkillOpt input"));
        }
        for value in [
            &self.experiment_id,
            &self.baseline_version_id,
            &self.skill.id,
            &self.skill.version_id,
        ] {
            require_nonempty(value, "SkillOpt input identity")?;
        }
        if self.baseline_version_id != self.skill.version_id {
            return Err(DomainError::validation(
                "SkillOpt baseline_version_id does not match skill.version_id",
            ));
        }
        validate_hash(&self.skill.content_hash, "skill.content_hash")?;
        if sha256(self.skill.content.as_bytes()) != self.skill.content_hash {
            return Err(DomainError::validation(
                "SkillOpt baseline skill content hash does not match exact content bytes",
            ));
        }
        validate_hash(&self.training_bundle.sha256, "training_bundle.sha256")?;
        validate_hash(
            &self.training_bundle.manifest_hash,
            "training_bundle.manifest_hash",
        )?;
        validate_hash(&self.held_out_manifest_hash, "held_out_manifest_hash")?;
        if self.training_bundle.trajectory_count == 0
            || self.limits.max_input_bytes == 0
            || self.limits.max_patch_bytes == 0
            || self.limits.max_output_bytes == 0
            || self.limits.timeout_seconds == 0
        {
            return Err(DomainError::validation(
                "SkillOpt trajectory count and byte/time limits must be positive",
            ));
        }
        validate_relative_path(&self.training_bundle.path)?;
        validate_relative_path(&self.output_path)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillOptCandidate {
    pub content: String,
    pub patch: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillOptMetrics {
    pub baseline_score: f64,
    pub candidate_score: f64,
    pub validation_score: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillOptOptimizer {
    pub name: String,
    pub version: String,
    pub model: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillOptStatus {
    Candidate,
    NoChange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillOptOutput {
    pub schema_version: String,
    pub experiment_id: String,
    pub status: SkillOptStatus,
    #[serde(deserialize_with = "required_option")]
    pub candidate: Option<SkillOptCandidate>,
    pub metrics: SkillOptMetrics,
    pub optimizer: SkillOptOptimizer,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub ended_at: OffsetDateTime,
}

impl SkillOptOutput {
    pub fn from_json(input: &str) -> DomainResult<Self> {
        let value: Value = serde_json::from_str(input)
            .map_err(|_| DomainError::validation("SkillOpt output is not valid JSON"))?;
        require_version(&value, "SkillOpt output")?;
        let output: Self = serde_json::from_value(value).map_err(|_| {
            DomainError::validation("SkillOpt output does not match skillopt-output.v1")
        })?;
        output.validate()?;
        Ok(output)
    }

    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != "1.0" {
            return Err(schema_version_error("SkillOpt output"));
        }
        require_nonempty(&self.experiment_id, "SkillOpt output experiment_id")?;
        for value in [
            &self.optimizer.name,
            &self.optimizer.version,
            &self.optimizer.model,
        ] {
            require_nonempty(value, "SkillOpt optimizer identity")?;
        }
        for score in [
            self.metrics.baseline_score,
            self.metrics.candidate_score,
            self.metrics.validation_score,
        ] {
            if !score.is_finite() || !(0.0..=1.0).contains(&score) {
                return Err(DomainError::validation(
                    "SkillOpt self-reported metrics must be within zero and one",
                ));
            }
        }
        match (self.status, &self.candidate) {
            (SkillOptStatus::Candidate, Some(candidate)) => {
                validate_hash(&candidate.content_hash, "candidate.content_hash")?;
            }
            (SkillOptStatus::NoChange, None) => {}
            _ => {
                return Err(DomainError::validation(
                    "SkillOpt status and required nullable candidate disagree",
                ));
            }
        }
        if self.started_at > self.ended_at {
            return Err(DomainError::validation(
                "SkillOpt started_at must not follow ended_at",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkillOptResult {
    pub output: SkillOptOutput,
    pub optimizer: SkillOptimizerIdentity,
}

#[derive(Debug, Clone)]
pub struct SkillOptAdapter {
    program: PathBuf,
    arguments: Vec<String>,
    optimizer: SkillOptimizerIdentity,
    forbidden_secrets: Vec<String>,
}

#[derive(Debug)]
struct PreparedRequest {
    input_json: String,
    training_files: Vec<TrainingFile>,
}

type TrainingFile = (String, Vec<u8>);
type TrainingBundle = (String, Vec<TrainingFile>);

impl SkillOptAdapter {
    pub fn process_identity(program: impl AsRef<Path>) -> DomainResult<String> {
        process_identity(program)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        program: impl AsRef<Path>,
        arguments: Vec<String>,
        name: impl Into<String>,
        version: impl Into<String>,
        model: impl Into<String>,
        expected_process_hash: &str,
    ) -> DomainResult<Self> {
        let program = program.as_ref().canonicalize().map_err(|_| {
            DomainError::new(
                ErrorCode::NotFound,
                "SkillOpt executable cannot be canonicalized",
            )
        })?;
        if !program.is_file() {
            return Err(DomainError::validation(
                "SkillOpt executable must be a file",
            ));
        }
        let metadata = fs::metadata(&program).map_err(|_| {
            DomainError::new(ErrorCode::NotFound, "SkillOpt executable is unavailable")
        })?;
        if metadata.len() > MAX_EXECUTABLE_BYTES as u64 {
            return Err(DomainError::validation(
                "SkillOpt executable exceeds its hash limit",
            ));
        }
        let process_hash = process_identity(&program)?;
        if process_hash != expected_process_hash {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "SkillOpt executable hash does not match its pinned identity",
            ));
        }
        let optimizer = SkillOptimizerIdentity {
            name: name.into(),
            version: version.into(),
            model: model.into(),
            process_hash,
        };
        for value in [&optimizer.name, &optimizer.version, &optimizer.model] {
            require_nonempty(value, "SkillOpt optimizer identity")?;
        }
        Ok(Self {
            program,
            arguments,
            optimizer,
            forbidden_secrets: Vec::new(),
        })
    }

    pub fn with_forbidden_secret(mut self, secret: impl Into<String>) -> DomainResult<Self> {
        let secret = secret.into();
        if secret.len() < 4 {
            return Err(DomainError::validation(
                "forbidden SkillOpt secrets must contain at least four bytes",
            ));
        }
        self.forbidden_secrets.push(secret);
        Ok(self)
    }

    pub fn with_approved_environment_secrets(mut self) -> DomainResult<Self> {
        let secrets = std::env::vars()
            .filter_map(|(name, value)| name.strip_prefix("SINTERA_SECRET_").map(|_| value))
            .collect::<Vec<_>>();
        for secret in secrets {
            self = self.with_forbidden_secret(secret)?;
        }
        Ok(self)
    }

    pub fn optimizer(&self) -> &SkillOptimizerIdentity {
        &self.optimizer
    }

    pub fn run_serialized(
        &self,
        input: &str,
        staging_root: impl AsRef<Path>,
    ) -> DomainResult<SkillOptResult> {
        let input = SkillOptInput::from_json(input)?;
        self.run(&input, staging_root)
    }

    pub fn run(
        &self,
        input: &SkillOptInput,
        staging_root: impl AsRef<Path>,
    ) -> DomainResult<SkillOptResult> {
        let root = canonical_staging_root(staging_root.as_ref())?;
        let prepared = self.validate_request(input, &root)?;
        resolve_output(&root, &input.output_path)?;
        let output_directory = Path::new(&input.output_path)
            .parent()
            .and_then(Path::to_str)
            .ok_or_else(|| {
                policy_denied("SkillOpt output must have a dedicated parent directory")
            })?;
        let command = BoundedCommand::new(&self.program, self.arguments.clone(), &root)?
            .with_stdin(prepared.input_json.into_bytes())
            .with_timeout(Duration::from_secs(input.limits.timeout_seconds))
            .with_output_limits(
                input.limits.max_output_bytes as usize,
                input.limits.max_output_bytes.min(64 * 1024) as usize,
            )
            .with_filesystem_sandbox(&root, output_directory, &prepared.training_files)?
            .execute()?;
        if !command.status.success() {
            let diagnostic = self.forbidden_secrets.iter().fold(
                String::from_utf8_lossy(&command.stderr).into_owned(),
                |text, secret| text.replace(secret, "[REDACTED]"),
            );
            eprintln!("SkillOpt process stderr (sanitized): {diagnostic}");
            return Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "SkillOpt process exited unsuccessfully; raw stderr was discarded",
            ));
        }
        self.read_output(input, &root)
    }

    /// Validate and decode an existing output without launching another optimizer process.
    /// This supports crash recovery when output was written before its experiment decision committed.
    pub fn read_output(
        &self,
        input: &SkillOptInput,
        staging_root: impl AsRef<Path>,
    ) -> DomainResult<SkillOptResult> {
        let root = canonical_staging_root(staging_root.as_ref())?;
        self.validate_request(input, &root)?;
        let output_path = resolve_regular_file(&root, &input.output_path)?;
        let output_bytes = read_bounded(&output_path, input.limits.max_output_bytes)?;
        self.reject_secrets(&output_bytes)?;
        let output_json = String::from_utf8(output_bytes)
            .map_err(|_| DomainError::validation("SkillOpt output is not UTF-8 JSON"))?;
        let output = SkillOptOutput::from_json(&output_json)?;
        reject_json_secrets(
            &serde_json::to_value(&output).map_err(|_| {
                DomainError::validation("SkillOpt output cannot be inspected for secrets")
            })?,
            &self.forbidden_secrets,
        )?;
        self.validate_output(input, &output)?;
        Ok(SkillOptResult {
            output,
            optimizer: self.optimizer.clone(),
        })
    }

    fn validate_request(
        &self,
        input: &SkillOptInput,
        root: &Path,
    ) -> DomainResult<PreparedRequest> {
        input.validate()?;
        let input_json = serde_json::to_string(input)
            .map_err(|_| DomainError::validation("SkillOpt input cannot be serialized"))?;
        if input_json.len() > MAX_STDIN_BYTES {
            return Err(DomainError::validation(
                "SkillOpt input exceeds bounded stdin",
            ));
        }
        self.reject_secrets(input_json.as_bytes())?;
        let decoded_input = serde_json::to_value(input).map_err(|_| {
            DomainError::validation("SkillOpt input cannot be inspected for secrets")
        })?;
        reject_json_secrets(&decoded_input, &self.forbidden_secrets)?;
        for argument in &self.arguments {
            self.reject_secrets(argument.as_bytes())?;
        }
        let training_path = resolve_existing(root, &input.training_bundle.path)?;
        validate_mount_layout(input, &training_path)?;
        let remaining = input
            .limits
            .max_input_bytes
            .checked_sub(input_json.len() as u64)
            .ok_or_else(|| {
                DomainError::validation("SkillOpt input and training bundle exceed max_input_bytes")
            })?;
        let (bundle_hash, training_files) =
            hash_bundle(&training_path, remaining, &self.forbidden_secrets)?;
        if training_files.len() as u64 != input.training_bundle.trajectory_count {
            return Err(DomainError::validation(
                "SkillOpt staged trajectory count does not match training_bundle.trajectory_count",
            ));
        }
        if bundle_hash != input.training_bundle.sha256 {
            return Err(DomainError::validation(
                "SkillOpt training bundle SHA-256 does not match staged content",
            ));
        }
        let training_files = training_files
            .into_iter()
            .map(|(relative, bytes)| {
                let mount_path = if training_path.is_dir() {
                    join_relative(Path::new(&input.training_bundle.path), &relative)?
                        .to_str()
                        .map(ToOwned::to_owned)
                        .ok_or_else(|| {
                            DomainError::validation("SkillOpt mount path must be UTF-8")
                        })?
                } else {
                    input.training_bundle.path.clone()
                };
                Ok((mount_path, bytes))
            })
            .collect::<DomainResult<Vec<_>>>()?;
        Ok(PreparedRequest {
            input_json,
            training_files,
        })
    }

    fn validate_output(&self, input: &SkillOptInput, output: &SkillOptOutput) -> DomainResult<()> {
        if output.experiment_id != input.experiment_id
            || output.optimizer.name != self.optimizer.name
            || output.optimizer.version != self.optimizer.version
            || output.optimizer.model != self.optimizer.model
        {
            return Err(DomainError::validation(
                "SkillOpt output experiment or optimizer identity does not match the pinned request",
            ));
        }
        if let Some(candidate) = &output.candidate {
            if candidate.content_hash != sha256(candidate.content.as_bytes()) {
                return Err(DomainError::validation(
                    "SkillOpt candidate content hash does not match exact content bytes",
                ));
            }
            if candidate.patch.len() as u64 > input.limits.max_patch_bytes
                || candidate.content.len() as u64 > input.limits.max_patch_bytes
            {
                return Err(DomainError::validation(
                    "SkillOpt candidate patch or content exceeds max_patch_bytes",
                ));
            }
        }
        Ok(())
    }

    fn reject_secrets(&self, bytes: &[u8]) -> DomainResult<()> {
        if self
            .forbidden_secrets
            .iter()
            .any(|secret| contains_subslice(bytes, secret.as_bytes()))
        {
            return Err(policy_denied(
                "SkillOpt input, output, or arguments contain a forbidden credential",
            ));
        }
        Ok(())
    }
}

/// Hash both the pinned optimizer and its bubblewrap sandbox runtime.
pub fn process_identity(program: impl AsRef<Path>) -> DomainResult<String> {
    let program = program.as_ref().canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "SkillOpt executable cannot be canonicalized",
        )
    })?;
    let sandbox = sintera_providers::sandbox_executable()?;
    let optimizer_hash = read_hash_file(&program)?;
    let sandbox_hash = read_hash_file(&sandbox)?;
    Ok(sha256(
        format!("{optimizer_hash}:{sandbox_hash}").as_bytes(),
    ))
}

fn read_hash_file(path: &Path) -> DomainResult<String> {
    let metadata = fs::metadata(path)
        .map_err(|_| DomainError::new(ErrorCode::NotFound, "process executable is unavailable"))?;
    if metadata.len() > MAX_EXECUTABLE_BYTES as u64 {
        return Err(DomainError::validation(
            "process executable exceeds its hash limit",
        ));
    }
    let bytes = fs::read(path)
        .map_err(|_| DomainError::new(ErrorCode::NotFound, "process executable cannot be read"))?;
    Ok(sha256(&bytes))
}

fn hash_bundle(path: &Path, max_bytes: u64, secrets: &[String]) -> DomainResult<TrainingBundle> {
    let mut files = Vec::new();
    collect_bundle_files(path, path, &mut files)?;
    if files.is_empty() {
        return Err(DomainError::validation("SkillOpt training bundle is empty"));
    }
    if files.len() > MAX_BUNDLE_FILES {
        return Err(DomainError::validation(
            "SkillOpt training bundle contains too many files",
        ));
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));
    let total = files.iter().try_fold(0_u64, |total, (_, _, size)| {
        total
            .checked_add(*size)
            .ok_or_else(|| DomainError::validation("SkillOpt training bundle size overflow"))
    })?;
    if total > max_bytes {
        return Err(DomainError::validation(
            "SkillOpt input and training bundle exceed max_input_bytes",
        ));
    }
    let directory = path.is_dir();
    let mut hasher = Sha256::new();
    let mut training_files = Vec::new();
    for (relative, file, expected_size) in files {
        let bytes = fs::read(&file)
            .map_err(|_| DomainError::validation("SkillOpt training file cannot be read"))?;
        if bytes.len() as u64 != expected_size {
            return Err(DomainError::validation(
                "SkillOpt training file changed while it was staged",
            ));
        }
        if secrets
            .iter()
            .any(|secret| contains_subslice(&bytes, secret.as_bytes()))
        {
            return Err(policy_denied(
                "SkillOpt training bundle contains a forbidden credential",
            ));
        }
        validate_trajectory(&bytes, secrets)?;
        if directory {
            hasher.update((relative.len() as u64).to_le_bytes());
            hasher.update(relative.as_bytes());
            hasher.update((bytes.len() as u64).to_le_bytes());
        }
        hasher.update(&bytes);
        training_files.push((relative, bytes));
    }
    Ok((format!("{:x}", hasher.finalize()), training_files))
}

fn collect_bundle_files(
    root: &Path,
    path: &Path,
    files: &mut Vec<(String, PathBuf, u64)>,
) -> DomainResult<()> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| DomainError::validation("SkillOpt training path is unavailable"))?;
    if metadata.file_type().is_symlink() {
        return Err(policy_denied(
            "SkillOpt training path must not contain symlinks",
        ));
    }
    if metadata.is_file() {
        let relative = if root == path {
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("training")
                .to_owned()
        } else {
            path.strip_prefix(root)
                .map_err(|_| policy_denied("SkillOpt training path escapes its bundle"))?
                .to_str()
                .ok_or_else(|| DomainError::validation("SkillOpt training path must be UTF-8"))?
                .to_owned()
        };
        files.push((relative, path.to_path_buf(), metadata.len()));
        return Ok(());
    }
    if !metadata.is_dir() {
        return Err(policy_denied(
            "SkillOpt training input must be a file or directory",
        ));
    }
    let mut entries = fs::read_dir(path)
        .map_err(|_| DomainError::validation("SkillOpt training directory cannot be read"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| DomainError::validation("SkillOpt training directory entry is invalid"))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if files.len() >= MAX_BUNDLE_FILES {
            return Err(DomainError::validation(
                "SkillOpt training bundle contains too many files",
            ));
        }
        collect_bundle_files(root, &entry.path(), files)?;
    }
    Ok(())
}

fn validate_mount_layout(input: &SkillOptInput, training_source: &Path) -> DomainResult<()> {
    let training = Path::new(&input.training_bundle.path);
    let output = Path::new(&input.output_path);
    let output_parent = output.parent().unwrap_or_else(|| Path::new(""));
    if output_parent.as_os_str().is_empty()
        || output_parent.starts_with(training)
        || (training_source.is_dir() && training.starts_with(output_parent))
        || training.components().chain(output.components()).any(|component| {
            matches!(component, Component::Normal(part) if part == ".sintera" || part == ".git")
        })
    {
        return Err(policy_denied(
            "SkillOpt training input and writable output must be separate and must not expose registry metadata",
        ));
    }
    Ok(())
}

fn canonical_staging_root(path: &Path) -> DomainResult<PathBuf> {
    let root = path.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "SkillOpt staging root cannot be canonicalized",
        )
    })?;
    if !root.is_dir() {
        return Err(policy_denied("SkillOpt staging root must be a directory"));
    }
    Ok(root)
}

fn resolve_existing(root: &Path, relative: &str) -> DomainResult<PathBuf> {
    reject_symlink_components(root, Path::new(relative))?;
    let path = join_relative(root, relative)?;
    if fs::symlink_metadata(&path)
        .map_err(|_| DomainError::new(ErrorCode::NotFound, "SkillOpt path does not exist"))?
        .file_type()
        .is_symlink()
    {
        return Err(policy_denied("SkillOpt path must not be a symlink"));
    }
    let canonical = path.canonicalize().map_err(|_| {
        DomainError::new(ErrorCode::NotFound, "SkillOpt path cannot be canonicalized")
    })?;
    if !canonical.starts_with(root) {
        return Err(policy_denied("SkillOpt path escapes its staging root"));
    }
    Ok(canonical)
}

fn resolve_regular_file(root: &Path, relative: &str) -> DomainResult<PathBuf> {
    let path = resolve_existing(root, relative)?;
    if !fs::symlink_metadata(&path)
        .map_err(|_| DomainError::new(ErrorCode::NotFound, "SkillOpt output is unavailable"))?
        .is_file()
    {
        return Err(policy_denied("SkillOpt output must be a regular file"));
    }
    Ok(path)
}

fn resolve_output(root: &Path, relative: &str) -> DomainResult<PathBuf> {
    let path = join_relative(root, relative)?;
    if fs::symlink_metadata(&path).is_ok() {
        return Err(policy_denied("SkillOpt output path must not already exist"));
    }
    let parent = path
        .parent()
        .ok_or_else(|| policy_denied("SkillOpt output path has no parent directory"))?;
    let parent_relative = parent
        .strip_prefix(root)
        .map_err(|_| policy_denied("SkillOpt output parent escapes its staging root"))?;
    reject_symlink_components(root, parent_relative)?;
    fs::create_dir_all(parent).map_err(|_| {
        DomainError::new(
            ErrorCode::PolicyDenied,
            "SkillOpt output parent cannot be created without symlink or file conflicts",
        )
    })?;
    reject_symlink_components(root, parent_relative)?;
    let canonical_parent = parent.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "SkillOpt output parent cannot be canonicalized",
        )
    })?;
    if !canonical_parent.starts_with(root) {
        return Err(policy_denied(
            "SkillOpt output path escapes its staging root",
        ));
    }
    if fs::read_dir(parent)
        .map_err(|_| DomainError::validation("SkillOpt output directory cannot be read"))?
        .next()
        .is_some()
    {
        return Err(policy_denied(
            "SkillOpt output directory must be empty before process launch",
        ));
    }
    Ok(path)
}

fn reject_symlink_components(root: &Path, relative: &Path) -> DomainResult<()> {
    let mut current = root.to_path_buf();
    for component in relative.components() {
        if let Component::Normal(part) = component {
            current.push(part);
            match fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    return Err(policy_denied(
                        "SkillOpt training and output paths must not contain symlink components",
                    ));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                Err(_) => {
                    return Err(DomainError::new(
                        ErrorCode::NotFound,
                        "SkillOpt path component is unavailable",
                    ));
                }
            }
        }
    }
    Ok(())
}

fn join_relative(root: &Path, relative: &str) -> DomainResult<PathBuf> {
    validate_relative_path(relative)?;
    let mut path = root.to_path_buf();
    for component in Path::new(relative).components() {
        if let Component::Normal(part) = component {
            path.push(part);
        }
    }
    Ok(path)
}

fn validate_relative_path(path: &str) -> DomainResult<()> {
    if path.is_empty()
        || Path::new(path).is_absolute()
        || !Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(policy_denied(
            "SkillOpt paths must be nonempty relative paths without traversal",
        ));
    }
    Ok(())
}

fn read_bounded(path: &Path, max_bytes: u64) -> DomainResult<Vec<u8>> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    let file = options.open(path).map_err(|_| {
        DomainError::new(ErrorCode::NotFound, "SkillOpt output file cannot be opened")
    })?;
    if !file
        .metadata()
        .map_err(|_| DomainError::validation("SkillOpt output metadata is unavailable"))?
        .is_file()
    {
        return Err(policy_denied("SkillOpt output must be a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| DomainError::validation("SkillOpt output file cannot be read"))?;
    if bytes.len() as u64 > max_bytes {
        return Err(DomainError::validation(
            "SkillOpt output exceeds max_output_bytes",
        ));
    }
    Ok(bytes)
}

fn reject_json_secrets(value: &Value, secrets: &[String]) -> DomainResult<()> {
    match value {
        Value::String(text) => {
            if secrets
                .iter()
                .any(|secret| contains_subslice(text.as_bytes(), secret.as_bytes()))
            {
                return Err(policy_denied(
                    "SkillOpt decoded input or output contains a forbidden credential",
                ));
            }
            Ok(())
        }
        Value::Array(values) => {
            for value in values {
                reject_json_secrets(value, secrets)?;
            }
            Ok(())
        }
        Value::Object(values) => {
            for (key, value) in values {
                if secrets
                    .iter()
                    .any(|secret| contains_subslice(key.as_bytes(), secret.as_bytes()))
                {
                    return Err(policy_denied(
                        "SkillOpt decoded field name contains a forbidden credential",
                    ));
                }
                reject_json_secrets(value, secrets)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn validate_trajectory(bytes: &[u8], secrets: &[String]) -> DomainResult<()> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| DomainError::validation("SkillOpt training file is not trajectory.v1 JSON"))?;
    reject_json_secrets(&value, secrets)?;
    require_version(&value, "SkillOpt training trajectory")?;
    validate_fields(
        &value,
        &[
            "schema_version",
            "id",
            "run_id",
            "task_id",
            "session_id",
            "attempt",
            "provider",
            "model",
            "harness",
            "candidate_revision",
            "started_at",
            "ended_at",
            "messages",
            "artifacts",
            "redactions",
            "content_hash",
        ],
        &[],
    )?;
    for field in ["id", "run_id", "task_id", "session_id", "provider", "model"] {
        require_nonempty(string_field(&value, field)?, "SkillOpt trajectory identity")?;
    }
    if value
        .get("attempt")
        .and_then(Value::as_u64)
        .is_none_or(|attempt| attempt == 0)
    {
        return Err(DomainError::validation(
            "SkillOpt trajectory attempt must be positive",
        ));
    }
    if !matches!(string_field(&value, "harness")?, "structured" | "freehand") {
        return Err(DomainError::validation(
            "SkillOpt trajectory harness is unsupported",
        ));
    }
    validate_hex(
        string_field(&value, "candidate_revision")?,
        40,
        "trajectory.candidate_revision",
    )?;
    let started_at = parse_timestamp(string_field(&value, "started_at")?)?;
    let ended_at = parse_timestamp(string_field(&value, "ended_at")?)?;
    if started_at > ended_at {
        return Err(DomainError::validation(
            "SkillOpt trajectory timestamps are reversed",
        ));
    }
    for message in array_field(&value, "messages")? {
        validate_fields(
            message,
            &["role", "content", "timestamp"],
            &["tool_call_id"],
        )?;
        if !matches!(
            string_field(message, "role")?,
            "system" | "user" | "assistant" | "tool"
        ) {
            return Err(DomainError::validation(
                "SkillOpt trajectory message role is invalid",
            ));
        }
        if !message.get("content").is_some_and(Value::is_string) {
            return Err(DomainError::validation(
                "SkillOpt trajectory message content must be a string",
            ));
        }
        parse_timestamp(string_field(message, "timestamp")?)?;
        if let Some(tool_call_id) = message.get("tool_call_id") {
            require_nonempty(
                tool_call_id.as_str().ok_or_else(|| {
                    DomainError::validation("SkillOpt tool_call_id must be a string")
                })?,
                "SkillOpt tool_call_id",
            )?;
        }
    }
    for artifact in array_field(&value, "artifacts")? {
        validate_fields(artifact, &["path", "sha256"], &[])?;
        require_nonempty(string_field(artifact, "path")?, "SkillOpt artifact path")?;
        validate_hash(
            string_field(artifact, "sha256")?,
            "trajectory.artifact.sha256",
        )?;
    }
    for redaction in array_field(&value, "redactions")? {
        validate_fields(redaction, &["rule", "count"], &[])?;
        require_nonempty(string_field(redaction, "rule")?, "SkillOpt redaction rule")?;
        if redaction
            .get("count")
            .and_then(Value::as_u64)
            .is_none_or(|count| count == 0)
        {
            return Err(DomainError::validation(
                "SkillOpt redaction count must be positive",
            ));
        }
    }
    let supplied_hash = string_field(&value, "content_hash")?;
    validate_hash(supplied_hash, "trajectory.content_hash")?;
    let mut canonical = value.clone();
    canonical
        .as_object_mut()
        .expect("trajectory object was validated")
        .remove("content_hash");
    let canonical = serde_json::to_vec(&canonical)
        .map_err(|_| DomainError::validation("SkillOpt trajectory cannot be canonicalized"))?;
    if sha256(&canonical) != supplied_hash {
        return Err(DomainError::validation(
            "SkillOpt trajectory content_hash does not match canonical content",
        ));
    }
    Ok(())
}

fn validate_fields(value: &Value, required: &[&str], optional: &[&str]) -> DomainResult<()> {
    let object = value
        .as_object()
        .ok_or_else(|| DomainError::validation("SkillOpt trajectory member must be an object"))?;
    if required.iter().any(|field| !object.contains_key(*field))
        || object
            .keys()
            .any(|field| !required.contains(&field.as_str()) && !optional.contains(&field.as_str()))
    {
        return Err(DomainError::validation(
            "SkillOpt trajectory fields do not match trajectory.v1",
        ));
    }
    Ok(())
}

fn string_field<'a>(value: &'a Value, field: &str) -> DomainResult<&'a str> {
    value.get(field).and_then(Value::as_str).ok_or_else(|| {
        DomainError::validation(format!("SkillOpt trajectory {field} must be a string"))
    })
}

fn array_field<'a>(value: &'a Value, field: &str) -> DomainResult<&'a [Value]> {
    value
        .get(field)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| {
            DomainError::validation(format!("SkillOpt trajectory {field} must be an array"))
        })
}

fn parse_timestamp(value: &str) -> DomainResult<OffsetDateTime> {
    OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339)
        .map_err(|_| DomainError::validation("SkillOpt trajectory timestamp must be RFC 3339"))
}

fn require_version(value: &Value, name: &str) -> DomainResult<()> {
    if value.get("schema_version").and_then(Value::as_str) != Some("1.0") {
        return Err(schema_version_error(name));
    }
    Ok(())
}

fn schema_version_error(name: &str) -> DomainError {
    DomainError::new(
        ErrorCode::SchemaVersionUnsupported,
        format!("{name} must use exact schema version 1.0"),
    )
}

fn validate_hash(hash: &str, field: &str) -> DomainResult<()> {
    validate_hex(hash, 64, field)
}

fn validate_hex(hash: &str, length: usize, field: &str) -> DomainResult<()> {
    if hash.len() != length
        || !hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(DomainError::validation(format!(
            "{field} must contain {length} lowercase hexadecimal characters"
        )));
    }
    Ok(())
}

fn require_nonempty(value: &str, field: &str) -> DomainResult<()> {
    if value.trim().is_empty() {
        return Err(DomainError::validation(format!("{field} must be nonempty")));
    }
    Ok(())
}

fn policy_denied(message: &str) -> DomainError {
    DomainError::new(ErrorCode::PolicyDenied, message)
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}
