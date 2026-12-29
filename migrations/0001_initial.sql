BEGIN IMMEDIATE;

CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY CHECK (version > 0),
    applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE events (
    event_id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL,
    sequence INTEGER NOT NULL CHECK (sequence > 0),
    request_id TEXT,
    event_json TEXT NOT NULL,
    UNIQUE (run_id, sequence),
    UNIQUE (run_id, request_id)
);

CREATE TABLE runs (
    id TEXT PRIMARY KEY,
    state TEXT NOT NULL,
    document TEXT NOT NULL
);

CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id),
    key TEXT NOT NULL,
    state TEXT NOT NULL,
    attempt INTEGER NOT NULL CHECK (attempt >= 0),
    document TEXT NOT NULL,
    UNIQUE (run_id, key)
);

CREATE TABLE agent_sessions (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    generation INTEGER NOT NULL CHECK (generation > 0),
    state TEXT NOT NULL,
    document TEXT NOT NULL,
    UNIQUE (task_id, generation)
);

CREATE TABLE leases (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    session_id TEXT NOT NULL REFERENCES agent_sessions(id),
    generation INTEGER NOT NULL CHECK (generation > 0),
    document TEXT NOT NULL,
    UNIQUE (task_id, generation)
);

INSERT INTO schema_migrations (version) VALUES (1);
PRAGMA user_version = 1;

COMMIT;
