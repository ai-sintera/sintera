use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sintera_domain::{
    DomainError, ErrorCode, Experiment, ExperimentState, Skill, SkillDecision, SkillDecisionKind,
    SkillVersion, SkillVersionStatus,
};

use super::{StorageError, StorageResult, Store};

impl Store {
    pub fn register_skill(&mut self, skill: Skill, version: SkillVersion) -> StorageResult<()> {
        skill.validate()?;
        version.validate()?;
        if version.status != SkillVersionStatus::Accepted
            || version.parent_version_id.is_some()
            || version.skill_id != skill.id
            || skill.current_version_id != version.version_id
        {
            return Err(DomainError::validation(
                "genesis registration requires one accepted version matching the skill current pointer",
            )
            .into());
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing_skill = load_skill(&transaction, &skill.id)?;
        let existing_version = load_skill_version(&transaction, &version.version_id)?;
        if existing_skill.as_ref() == Some(&skill) && existing_version.as_ref() == Some(&version) {
            return Ok(());
        }
        if existing_skill.is_some() || existing_version.is_some() {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "skill or genesis version identity already exists with different content",
            )
            .into());
        }
        insert_skill(&transaction, &skill)?;
        insert_version(&transaction, &version)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn register_candidate(&mut self, version: SkillVersion) -> StorageResult<()> {
        version.validate()?;
        if version.status != SkillVersionStatus::Candidate {
            return Err(
                DomainError::validation("registered candidate must have candidate status").into(),
            );
        }
        let parent_id = version.parent_version_id.as_deref().ok_or_else(|| {
            DomainError::validation("candidate SkillVersion.parent_version_id is required")
        })?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(existing) = load_skill_version(&transaction, &version.version_id)? {
            if existing == version {
                return Ok(());
            }
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "SkillVersion.content or identity is immutable",
            )
            .into());
        }
        let skill = require_skill(&transaction, &version.skill_id)?;
        let parent = require_skill_version(&transaction, parent_id)?;
        if parent.skill_id != skill.id
            || !matches!(
                parent.status,
                SkillVersionStatus::Accepted | SkillVersionStatus::Superseded
            )
        {
            return Err(DomainError::new(
                ErrorCode::InvalidTransition,
                "candidate parent must be an accepted or superseded version of the same skill",
            )
            .into());
        }
        insert_version(&transaction, &version)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn skill(&self, skill_id: &str) -> StorageResult<Option<Skill>> {
        load_skill(&self.connection, skill_id)
    }

    pub fn skill_version(&self, version_id: &str) -> StorageResult<Option<SkillVersion>> {
        let version = load_skill_version(&self.connection, version_id)?;
        if let Some(version) = &version {
            validate_skill_lineage(&self.connection, version)?;
        }
        Ok(version)
    }

    pub fn skill_versions(&self, skill_id: &str) -> StorageResult<Vec<SkillVersion>> {
        let mut statement = self.connection.prepare(
            "SELECT document FROM skill_versions WHERE skill_id = ?1 ORDER BY created_at, id",
        )?;
        let documents = statement
            .query_map([skill_id], |row| row.get::<usize, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut versions = Vec::new();
        for document in documents {
            let version = parse_version(&document)?;
            versions.push(
                load_skill_version(&self.connection, &version.version_id)?.ok_or_else(|| {
                    StorageError::Migration(
                        "SkillVersion disappeared during history read".to_owned(),
                    )
                })?,
            );
        }
        for version in &versions {
            validate_skill_lineage(&self.connection, version)?;
        }
        Ok(versions)
    }

    pub fn experiment(&self, experiment_id: &str) -> StorageResult<Option<Experiment>> {
        load_experiment(&self.connection, experiment_id)
    }

    pub fn skill_decision(&self, decision_id: &str) -> StorageResult<Option<SkillDecision>> {
        load_decision(&self.connection, decision_id)
    }

    pub fn skill_decisions(&self, skill_id: &str) -> StorageResult<Vec<SkillDecision>> {
        let mut statement = self
            .connection
            .prepare("SELECT document FROM skill_decisions WHERE skill_id = ?1 ORDER BY rowid")?;
        let documents = statement
            .query_map([skill_id], |row| row.get::<usize, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut decisions = Vec::new();
        for document in documents {
            let decision = parse_decision(&document)?;
            decisions.push(
                load_decision(&self.connection, &decision.decision_id)?.ok_or_else(|| {
                    StorageError::Migration(
                        "SkillDecision disappeared during history read".to_owned(),
                    )
                })?,
            );
        }
        Ok(decisions)
    }

    pub fn save_experiment(&mut self, experiment: Experiment) -> StorageResult<()> {
        experiment.validate()?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous = load_experiment(&transaction, &experiment.id)?;
        if previous.as_ref() == Some(&experiment) {
            return Ok(());
        }
        if let Some(previous) = previous {
            if previous.id != experiment.id
                || previous.skill_id != experiment.skill_id
                || previous.baseline_version_id != experiment.baseline_version_id
                || previous.dataset_manifest_hash != experiment.dataset_manifest_hash
                || previous.held_out_manifest_hash != experiment.held_out_manifest_hash
                || previous.seed != experiment.seed
                || previous.created_at != experiment.created_at
                || (previous.candidate_version_id.is_some()
                    && previous.candidate_version_id != experiment.candidate_version_id)
                || (previous.evaluation.is_some() && previous.evaluation != experiment.evaluation)
            {
                return Err(DomainError::new(
                    ErrorCode::EvidenceImmutable,
                    "Experiment immutable fields cannot change",
                )
                .into());
            }
            let mut expected = previous.clone();
            match (previous.state, experiment.state) {
                (ExperimentState::Baseline, ExperimentState::Optimizing) => {
                    expected.begin_optimizing()?;
                }
                (ExperimentState::Optimizing, ExperimentState::Optimizing) => {
                    expected.attach_candidate(
                        experiment.candidate_version_id.clone().ok_or_else(|| {
                            DomainError::validation("candidate attachment is missing")
                        })?,
                    )?;
                }
                (ExperimentState::Optimizing, ExperimentState::Validating) => {
                    if expected.candidate_version_id.is_none() {
                        expected.attach_candidate(
                            experiment.candidate_version_id.clone().ok_or_else(|| {
                                DomainError::validation("candidate attachment is missing")
                            })?,
                        )?;
                    }
                    expected.attach_evaluation(experiment.evaluation.clone().ok_or_else(
                        || DomainError::validation("evaluation attachment is missing"),
                    )?)?;
                }
                _ => {
                    return Err(DomainError::new(
                        ErrorCode::InvalidTransition,
                        "Experiment transition requires its guarded operation or decision",
                    )
                    .into());
                }
            }
            if expected != experiment {
                return Err(DomainError::validation(
                    "Experiment projection does not match its validated transition",
                )
                .into());
            }
            validate_experiment_links(&transaction, &experiment, false)?;
            update_experiment(&transaction, &experiment)?;
        } else {
            if experiment.state != ExperimentState::Baseline {
                return Err(DomainError::new(
                    ErrorCode::InvalidTransition,
                    "initial persisted Experiment must be in baseline state",
                )
                .into());
            }
            validate_experiment_links(&transaction, &experiment, true)?;
            insert_experiment(&transaction, &experiment)?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn record_skill_decision(&mut self, decision: SkillDecision) -> StorageResult<()> {
        decision.validate()?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(existing) = load_decision(&transaction, &decision.decision_id)? {
            if existing == decision {
                return Ok(());
            }
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "SkillDecision.decision_id is immutable",
            )
            .into());
        }
        match decision.kind {
            SkillDecisionKind::Promoted => apply_promotion(&transaction, &decision)?,
            SkillDecisionKind::Rejected => apply_rejection(&transaction, &decision)?,
            SkillDecisionKind::RolledBack => apply_rollback(&transaction, &decision)?,
        }
        insert_decision(&transaction, &decision)?;
        transaction.commit()?;
        Ok(())
    }
}

fn apply_promotion(transaction: &Transaction<'_>, decision: &SkillDecision) -> StorageResult<()> {
    let experiment_id = required_id(decision.experiment_id.as_deref(), "promotion experiment")?;
    let from_id = required_id(
        decision.from_version_id.as_deref(),
        "promotion from_version_id",
    )?;
    let target_id = required_id(
        decision.target_version_id.as_deref(),
        "promotion target_version_id",
    )?;
    let mut experiment = require_experiment(transaction, experiment_id)?;
    if experiment.state != ExperimentState::Validating
        || experiment.evaluation != decision.evaluation
    {
        return Err(promotion_gate_failed(
            "promotion does not match the experiment's independent validating evaluation",
        )
        .into());
    }
    let mut skill = require_skill(transaction, &decision.skill_id)?;
    let mut baseline = require_skill_version(transaction, from_id)?;
    let mut candidate = require_skill_version(transaction, target_id)?;
    if skill.current_version_id != from_id
        || experiment.baseline_version_id != from_id
        || experiment.candidate_version_id.as_deref() != Some(target_id)
        || baseline.status != SkillVersionStatus::Accepted
        || candidate.status != SkillVersionStatus::Candidate
        || candidate.skill_id != skill.id
        || candidate.parent_version_id.as_deref() != Some(from_id)
        || decision.target_content_hash != Some(candidate.content_hash.clone())
    {
        return Err(promotion_gate_failed(
            "promotion failed current, parent, candidate, or content-hash validation",
        )
        .into());
    }
    let evaluation = decision
        .evaluation
        .as_ref()
        .ok_or_else(|| promotion_gate_failed("promotion requires independent evaluation"))?;
    evaluation.verify_against(Some(&baseline), &candidate)?;
    if !evaluation.gate_failures.is_empty() {
        return Err(
            promotion_gate_failed("regressed or failed evaluation cannot be promoted").into(),
        );
    }
    baseline.transition_to(SkillVersionStatus::Superseded)?;
    candidate.transition_to(SkillVersionStatus::Accepted)?;
    experiment.transition_to(ExperimentState::Promoted)?;
    skill.current_version_id = target_id.to_owned();
    skill.validate()?;
    update_version(transaction, &baseline)?;
    update_version(transaction, &candidate)?;
    update_experiment(transaction, &experiment)?;
    update_skill(transaction, &skill)?;
    Ok(())
}

fn apply_rejection(transaction: &Transaction<'_>, decision: &SkillDecision) -> StorageResult<()> {
    let experiment_id = required_id(decision.experiment_id.as_deref(), "rejection experiment")?;
    let from_id = required_id(
        decision.from_version_id.as_deref(),
        "rejection from_version_id",
    )?;
    let mut experiment = require_experiment(transaction, experiment_id)?;
    if !matches!(
        experiment.state,
        ExperimentState::Optimizing | ExperimentState::Validating
    ) || experiment.baseline_version_id != from_id
        || experiment.skill_id != decision.skill_id
        || experiment.candidate_version_id != decision.target_version_id
        || experiment.evaluation != decision.evaluation
    {
        return Err(DomainError::new(
            ErrorCode::InvalidTransition,
            "rejection does not match the current experiment and attached evaluation",
        )
        .into());
    }
    let skill = require_skill(transaction, &decision.skill_id)?;
    let baseline = require_skill_version(transaction, from_id)?;
    if baseline.skill_id != skill.id
        || !matches!(
            baseline.status,
            SkillVersionStatus::Accepted | SkillVersionStatus::Superseded
        )
    {
        return Err(promotion_gate_failed(
            "rejection baseline must be an accepted or superseded version of the same skill",
        )
        .into());
    }
    if let Some(candidate_id) = &experiment.candidate_version_id {
        let mut candidate = require_skill_version(transaction, candidate_id)?;
        if candidate.skill_id != skill.id
            || decision.target_content_hash != Some(candidate.content_hash.clone())
        {
            return Err(promotion_gate_failed(
                "rejection candidate identity or hash does not match",
            )
            .into());
        }
        if let Some(evaluation) = &decision.evaluation {
            evaluation.verify_against(Some(&baseline), &candidate)?;
        }
        if candidate.status == SkillVersionStatus::Candidate {
            candidate.transition_to(SkillVersionStatus::Rejected)?;
            update_version(transaction, &candidate)?;
        }
    } else if decision.target_content_hash.is_some() || decision.evaluation.is_some() {
        return Err(DomainError::validation(
            "adapter rejection without candidate cannot contain candidate evidence",
        )
        .into());
    }
    experiment.transition_to(ExperimentState::Rejected)?;
    update_experiment(transaction, &experiment)?;
    Ok(())
}

fn apply_rollback(transaction: &Transaction<'_>, decision: &SkillDecision) -> StorageResult<()> {
    let from_id = required_id(
        decision.from_version_id.as_deref(),
        "rollback from_version_id",
    )?;
    let target_id = required_id(
        decision.target_version_id.as_deref(),
        "rollback target_version_id",
    )?;
    let mut skill = require_skill(transaction, &decision.skill_id)?;
    let mut current = require_skill_version(transaction, from_id)?;
    let mut target = require_skill_version(transaction, target_id)?;
    if skill.current_version_id != from_id
        || current.status != SkillVersionStatus::Accepted
        || target.status != SkillVersionStatus::Superseded
        || target.skill_id != skill.id
        || decision.target_content_hash != Some(target.content_hash.clone())
        || from_id == target_id
    {
        return Err(DomainError::new(
            ErrorCode::InvalidTransition,
            "rollback requires current accepted content and a distinct superseded target with exact hash",
        )
        .into());
    }
    current.transition_to(SkillVersionStatus::Superseded)?;
    target.transition_to(SkillVersionStatus::Accepted)?;
    skill.current_version_id = target_id.to_owned();
    skill.validate()?;
    update_version(transaction, &current)?;
    update_version(transaction, &target)?;
    update_skill(transaction, &skill)?;
    Ok(())
}

fn validate_experiment_links(
    connection: &Connection,
    experiment: &Experiment,
    require_current: bool,
) -> StorageResult<()> {
    let skill = require_skill(connection, &experiment.skill_id)?;
    let baseline = require_skill_version(connection, &experiment.baseline_version_id)?;
    let baseline_allowed = baseline.skill_id == skill.id
        && if require_current {
            skill.current_version_id == baseline.version_id
                && baseline.status == SkillVersionStatus::Accepted
        } else {
            matches!(
                baseline.status,
                SkillVersionStatus::Accepted | SkillVersionStatus::Superseded
            )
        };
    if !baseline_allowed {
        return Err(promotion_gate_failed(
            "Experiment baseline must be current for a new experiment or accepted/superseded lineage for resume",
        )
        .into());
    }
    if let Some(candidate_id) = &experiment.candidate_version_id {
        let candidate = require_skill_version(connection, candidate_id)?;
        if candidate.skill_id != skill.id {
            return Err(DomainError::validation(
                "Experiment candidate must belong to the same skill",
            )
            .into());
        }
    }
    Ok(())
}

fn insert_skill(transaction: &Transaction<'_>, skill: &Skill) -> StorageResult<()> {
    let document = serde_json::to_string(skill)?;
    transaction
        .execute(
            "INSERT INTO skills (id, name, current_version_id, document) VALUES (?1, ?2, ?3, ?4)",
            params![skill.id, skill.name, skill.current_version_id, document],
        )
        .map_err(map_registry_sql)?;
    Ok(())
}

fn update_skill(transaction: &Transaction<'_>, skill: &Skill) -> StorageResult<()> {
    let document = serde_json::to_string(skill)?;
    transaction
        .execute(
            "UPDATE skills SET current_version_id = ?2, document = ?3 WHERE id = ?1",
            params![skill.id, skill.current_version_id, document],
        )
        .map_err(map_registry_sql)?;
    Ok(())
}

fn insert_version(transaction: &Transaction<'_>, version: &SkillVersion) -> StorageResult<()> {
    let document = serde_json::to_string(version)?;
    transaction
        .execute(
            "INSERT INTO skill_versions
             (id, skill_id, version, content_hash, parent_version_id, status, content, document, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                version.version_id,
                version.skill_id,
                version.version,
                version.content_hash,
                version.parent_version_id,
                version_status_name(version.status),
                version.content,
                document,
                document_created_at(version)?
            ],
        )
        .map_err(map_registry_sql)?;
    Ok(())
}

fn update_version(transaction: &Transaction<'_>, version: &SkillVersion) -> StorageResult<()> {
    let document = serde_json::to_string(version)?;
    transaction
        .execute(
            "UPDATE skill_versions SET status = ?2, document = ?3 WHERE id = ?1",
            params![
                version.version_id,
                version_status_name(version.status),
                document
            ],
        )
        .map_err(map_registry_sql)?;
    Ok(())
}

fn insert_experiment(transaction: &Transaction<'_>, experiment: &Experiment) -> StorageResult<()> {
    let document = serde_json::to_string(experiment)?;
    transaction
        .execute(
            "INSERT INTO experiments (id, skill_id, baseline_version_id, candidate_version_id, state, document)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                experiment.id,
                experiment.skill_id,
                experiment.baseline_version_id,
                experiment.candidate_version_id,
                experiment_state_name(experiment.state),
                document
            ],
        )
        .map_err(map_registry_sql)?;
    Ok(())
}

fn update_experiment(transaction: &Transaction<'_>, experiment: &Experiment) -> StorageResult<()> {
    let document = serde_json::to_string(experiment)?;
    transaction
        .execute(
            "UPDATE experiments SET candidate_version_id = ?2, state = ?3, document = ?4 WHERE id = ?1",
            params![
                experiment.id,
                experiment.candidate_version_id,
                experiment_state_name(experiment.state),
                document
            ],
        )
        .map_err(map_registry_sql)?;
    Ok(())
}

fn insert_decision(transaction: &Transaction<'_>, decision: &SkillDecision) -> StorageResult<()> {
    let document = serde_json::to_string(decision)?;
    transaction
        .execute(
            "INSERT INTO skill_decisions (id, skill_id, experiment_id, kind, document, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                decision.decision_id,
                decision.skill_id,
                decision.experiment_id,
                decision_kind_name(decision.kind),
                document,
                document_created_at(decision)?
            ],
        )
        .map_err(map_registry_sql)?;
    Ok(())
}

fn load_skill(connection: &Connection, skill_id: &str) -> StorageResult<Option<Skill>> {
    let row = connection
        .query_row(
            "SELECT name, current_version_id, document FROM skills WHERE id = ?1",
            [skill_id],
            |row| {
                Ok((
                    row.get::<usize, String>(0)?,
                    row.get::<usize, String>(1)?,
                    row.get::<usize, String>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((name, current, document)) = row else {
        return Ok(None);
    };
    let skill: Skill = parse_document(&document)?;
    skill.validate()?;
    if skill.id != skill_id || skill.name != name || skill.current_version_id != current {
        return Err(StorageError::Migration(
            "stored Skill columns do not match its document".to_owned(),
        ));
    }
    Ok(Some(skill))
}

fn load_skill_version(
    connection: &Connection,
    version_id: &str,
) -> StorageResult<Option<SkillVersion>> {
    let row = connection
        .query_row(
            "SELECT skill_id, version, content_hash, parent_version_id, status, content, document, created_at
             FROM skill_versions WHERE id = ?1",
            [version_id],
            |row| {
                Ok((
                    row.get::<usize, String>(0)?,
                    row.get::<usize, String>(1)?,
                    row.get::<usize, String>(2)?,
                    row.get::<usize, Option<String>>(3)?,
                    row.get::<usize, String>(4)?,
                    row.get::<usize, String>(5)?,
                    row.get::<usize, String>(6)?,
                    row.get::<usize, String>(7)?,
                ))
            },
        )
        .optional()?;
    let Some((skill_id, version, hash, parent, status, content, document, created_at)) = row else {
        return Ok(None);
    };
    let skill_version: SkillVersion = parse_document(&document)?;
    skill_version.validate()?;
    if skill_version.version_id != version_id
        || skill_version.skill_id != skill_id
        || skill_version.version != version
        || skill_version.content_hash != hash
        || skill_version.parent_version_id != parent
        || version_status_name(skill_version.status) != status
        || skill_version.content != content
        || document_created_at(&skill_version)? != created_at
    {
        return Err(StorageError::Migration(
            "stored SkillVersion columns do not match its document".to_owned(),
        ));
    }
    Ok(Some(skill_version))
}

fn load_experiment(
    connection: &Connection,
    experiment_id: &str,
) -> StorageResult<Option<Experiment>> {
    let row = connection
        .query_row(
            "SELECT skill_id, baseline_version_id, candidate_version_id, state, document
             FROM experiments WHERE id = ?1",
            [experiment_id],
            |row| {
                Ok((
                    row.get::<usize, String>(0)?,
                    row.get::<usize, String>(1)?,
                    row.get::<usize, Option<String>>(2)?,
                    row.get::<usize, String>(3)?,
                    row.get::<usize, String>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((skill_id, baseline, candidate, state, document)) = row else {
        return Ok(None);
    };
    let experiment: Experiment = parse_document(&document)?;
    experiment.validate()?;
    if experiment.id != experiment_id
        || experiment.skill_id != skill_id
        || experiment.baseline_version_id != baseline
        || experiment.candidate_version_id != candidate
        || experiment_state_name(experiment.state) != state
    {
        return Err(StorageError::Migration(
            "stored Experiment columns do not match its document".to_owned(),
        ));
    }
    Ok(Some(experiment))
}

fn load_decision(
    connection: &Connection,
    decision_id: &str,
) -> StorageResult<Option<SkillDecision>> {
    let row = connection
        .query_row(
            "SELECT skill_id, experiment_id, kind, document, created_at FROM skill_decisions WHERE id = ?1",
            [decision_id],
            |row| {
                Ok((
                    row.get::<usize, String>(0)?,
                    row.get::<usize, Option<String>>(1)?,
                    row.get::<usize, String>(2)?,
                    row.get::<usize, String>(3)?,
                    row.get::<usize, String>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((skill_id, experiment_id, kind, document, created_at)) = row else {
        return Ok(None);
    };
    let decision: SkillDecision = parse_document(&document)?;
    decision.validate()?;
    if decision.decision_id != decision_id
        || decision.skill_id != skill_id
        || decision.experiment_id != experiment_id
        || decision_kind_name(decision.kind) != kind
        || document_created_at(&decision)? != created_at
    {
        return Err(StorageError::Migration(
            "stored SkillDecision columns do not match its document".to_owned(),
        ));
    }
    Ok(Some(decision))
}

fn require_skill(connection: &Connection, skill_id: &str) -> StorageResult<Skill> {
    load_skill(connection, skill_id)?.ok_or_else(|| {
        DomainError::new(ErrorCode::NotFound, format!("unknown Skill.id: {skill_id}")).into()
    })
}

fn require_skill_version(connection: &Connection, version_id: &str) -> StorageResult<SkillVersion> {
    let version = load_skill_version(connection, version_id)?.ok_or_else(|| {
        DomainError::new(
            ErrorCode::NotFound,
            format!("unknown SkillVersion.version_id: {version_id}"),
        )
    })?;
    validate_skill_lineage(connection, &version)?;
    Ok(version)
}

fn validate_skill_lineage(connection: &Connection, version: &SkillVersion) -> StorageResult<()> {
    let mut seen = std::collections::BTreeSet::new();
    let mut current = version.clone();
    loop {
        if !seen.insert(current.version_id.clone()) {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "SkillVersion parent lineage contains a cycle",
            )
            .into());
        }
        let Some(parent_id) = &current.parent_version_id else {
            break;
        };
        let parent = load_skill_version(connection, parent_id)?.ok_or_else(|| {
            DomainError::new(
                ErrorCode::EvidenceImmutable,
                format!("SkillVersion parent is missing: {parent_id}"),
            )
        })?;
        if parent.skill_id != current.skill_id || parent.created_at > current.created_at {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "SkillVersion parent lineage crosses skills or moves backward in time",
            )
            .into());
        }
        current = parent;
    }
    Ok(())
}

fn require_experiment(connection: &Connection, experiment_id: &str) -> StorageResult<Experiment> {
    load_experiment(connection, experiment_id)?.ok_or_else(|| {
        DomainError::new(
            ErrorCode::NotFound,
            format!("unknown Experiment.id: {experiment_id}"),
        )
        .into()
    })
}

fn parse_version(document: &str) -> StorageResult<SkillVersion> {
    let version: SkillVersion = parse_document(document)?;
    version.validate()?;
    Ok(version)
}

fn parse_decision(document: &str) -> StorageResult<SkillDecision> {
    let decision: SkillDecision = parse_document(document)?;
    decision.validate()?;
    Ok(decision)
}

fn parse_document<T: serde::de::DeserializeOwned>(document: &str) -> StorageResult<T> {
    Ok(serde_json::from_str(document)?)
}

fn document_created_at<T: serde::Serialize>(document: &T) -> StorageResult<String> {
    let value = serde_json::to_value(document)?;
    value
        .get("created_at")
        .and_then(|value| value.as_str())
        .map(ToOwned::to_owned)
        .ok_or_else(|| {
            DomainError::validation("skill document created_at must be an RFC 3339 string").into()
        })
}

fn required_id<'a>(value: Option<&'a str>, field: &str) -> StorageResult<&'a str> {
    value.ok_or_else(|| DomainError::validation(format!("{field} is required")).into())
}

fn promotion_gate_failed(message: &str) -> DomainError {
    DomainError::new(ErrorCode::PromotionGateFailed, message)
}

fn map_registry_sql(error: rusqlite::Error) -> StorageError {
    if matches!(
        &error,
        rusqlite::Error::SqliteFailure(code, _)
            if code.code == rusqlite::ErrorCode::ConstraintViolation
    ) {
        DomainError::new(
            ErrorCode::InvalidTransition,
            "SQLite skill registry constraint rejected the transition",
        )
        .into()
    } else {
        StorageError::Sqlite(error)
    }
}

fn version_status_name(status: SkillVersionStatus) -> &'static str {
    match status {
        SkillVersionStatus::Candidate => "candidate",
        SkillVersionStatus::Accepted => "accepted",
        SkillVersionStatus::Rejected => "rejected",
        SkillVersionStatus::Superseded => "superseded",
    }
}

fn experiment_state_name(state: ExperimentState) -> &'static str {
    match state {
        ExperimentState::Draft => "draft",
        ExperimentState::Baseline => "baseline",
        ExperimentState::Optimizing => "optimizing",
        ExperimentState::Validating => "validating",
        ExperimentState::Promoted => "promoted",
        ExperimentState::Rejected => "rejected",
        ExperimentState::Failed => "failed",
    }
}

fn decision_kind_name(kind: SkillDecisionKind) -> &'static str {
    match kind {
        SkillDecisionKind::Promoted => "promoted",
        SkillDecisionKind::Rejected => "rejected",
        SkillDecisionKind::RolledBack => "rolled_back",
    }
}
