BEGIN IMMEDIATE;

CREATE TABLE skills (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    current_version_id TEXT NOT NULL REFERENCES skill_versions(id) DEFERRABLE INITIALLY DEFERRED,
    document TEXT NOT NULL
);

CREATE TABLE skill_versions (
    id TEXT PRIMARY KEY,
    skill_id TEXT NOT NULL REFERENCES skills(id),
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    parent_version_id TEXT REFERENCES skill_versions(id),
    status TEXT NOT NULL,
    content TEXT NOT NULL,
    document TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE (skill_id, version)
);

CREATE UNIQUE INDEX one_accepted_skill_version
ON skill_versions(skill_id)
WHERE status = 'accepted';

CREATE INDEX skill_versions_history
ON skill_versions(skill_id, created_at, id);

CREATE TABLE experiments (
    id TEXT PRIMARY KEY,
    skill_id TEXT NOT NULL REFERENCES skills(id),
    baseline_version_id TEXT NOT NULL REFERENCES skill_versions(id),
    candidate_version_id TEXT REFERENCES skill_versions(id),
    state TEXT NOT NULL,
    document TEXT NOT NULL
);

CREATE INDEX experiments_by_skill
ON experiments(skill_id, id);

CREATE TRIGGER experiments_immutable_update
BEFORE UPDATE ON experiments
WHEN json_extract(OLD.document, '$.skill_id') IS NOT json_extract(NEW.document, '$.skill_id')
  OR json_extract(OLD.document, '$.baseline_version_id') IS NOT json_extract(NEW.document, '$.baseline_version_id')
  OR json_extract(OLD.document, '$.dataset_manifest_hash') IS NOT json_extract(NEW.document, '$.dataset_manifest_hash')
  OR json_extract(OLD.document, '$.held_out_manifest_hash') IS NOT json_extract(NEW.document, '$.held_out_manifest_hash')
  OR json_extract(OLD.document, '$.seed') IS NOT json_extract(NEW.document, '$.seed')
  OR json_extract(OLD.document, '$.created_at') IS NOT json_extract(NEW.document, '$.created_at')
  OR (OLD.candidate_version_id IS NOT NULL AND OLD.candidate_version_id IS NOT NEW.candidate_version_id)
  OR (json_extract(OLD.document, '$.evaluation') IS NOT NULL
      AND json_extract(OLD.document, '$.evaluation') IS NOT json_extract(NEW.document, '$.evaluation'))
BEGIN
    SELECT RAISE(ABORT, 'experiment identity, benchmark, candidate, and evaluation are immutable');
END;

CREATE TABLE skill_decisions (
    id TEXT PRIMARY KEY,
    skill_id TEXT NOT NULL REFERENCES skills(id),
    experiment_id TEXT UNIQUE REFERENCES experiments(id),
    kind TEXT NOT NULL,
    document TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX skill_decisions_history
ON skill_decisions(skill_id, created_at, id);

CREATE TRIGGER skill_versions_document_insert_guard
BEFORE INSERT ON skill_versions
WHEN json_extract(NEW.document, '$.version_id') IS NOT NEW.id
  OR json_extract(NEW.document, '$.skill_id') IS NOT NEW.skill_id
  OR json_extract(NEW.document, '$.version') IS NOT NEW.version
  OR json_extract(NEW.document, '$.content_hash') IS NOT NEW.content_hash
  OR json_extract(NEW.document, '$.parent_version_id') IS NOT NEW.parent_version_id
  OR json_extract(NEW.document, '$.status') IS NOT NEW.status
  OR json_extract(NEW.document, '$.content') IS NOT NEW.content
  OR json_extract(NEW.document, '$.created_at') IS NOT NEW.created_at
BEGIN
    SELECT RAISE(ABORT, 'skill version document does not match registry columns');
END;

CREATE TRIGGER skill_versions_document_update_guard
BEFORE UPDATE OF document, status ON skill_versions
WHEN json_extract(NEW.document, '$.version_id') IS NOT NEW.id
  OR json_extract(NEW.document, '$.skill_id') IS NOT NEW.skill_id
  OR json_extract(NEW.document, '$.version') IS NOT NEW.version
  OR json_extract(NEW.document, '$.content_hash') IS NOT NEW.content_hash
  OR json_extract(NEW.document, '$.parent_version_id') IS NOT NEW.parent_version_id
  OR json_extract(NEW.document, '$.status') IS NOT NEW.status
  OR json_extract(NEW.document, '$.content') IS NOT NEW.content
  OR json_extract(NEW.document, '$.created_at') IS NOT NEW.created_at
BEGIN
    SELECT RAISE(ABORT, 'skill version document does not match registry columns');
END;

CREATE TRIGGER skill_versions_immutable_update
BEFORE UPDATE ON skill_versions
WHEN OLD.skill_id <> NEW.skill_id
  OR OLD.version <> NEW.version
  OR OLD.content_hash <> NEW.content_hash
  OR OLD.content <> NEW.content
  OR (OLD.parent_version_id IS NOT NEW.parent_version_id)
  OR OLD.created_at <> NEW.created_at
BEGIN
    SELECT RAISE(ABORT, 'skill version content and identity are immutable');
END;

CREATE TRIGGER skill_versions_immutable_delete
BEFORE DELETE ON skill_versions
BEGIN
    SELECT RAISE(ABORT, 'skill version history is append-only');
END;

CREATE TRIGGER skill_decisions_immutable_update
BEFORE UPDATE ON skill_decisions
BEGIN
    SELECT RAISE(ABORT, 'skill decisions are immutable');
END;

CREATE TRIGGER skill_decisions_immutable_delete
BEFORE DELETE ON skill_decisions
BEGIN
    SELECT RAISE(ABORT, 'skill decisions are append-only');
END;

INSERT INTO schema_migrations (version) VALUES (2);
PRAGMA user_version = 2;

COMMIT;
