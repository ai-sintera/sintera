#!/usr/bin/env python3
"""Execute T030 verification and independently replay its durable evidence."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import stat
import subprocess
import tempfile

import jsonschema


ROOT = Path(__file__).resolve().parents[1]
CONTRACTS = ROOT / "specs" / "001-mvp" / "contracts"
CANARY = "sintera-verification-fixture-credential-4b09f61c"


def git(repository: Path, *arguments: str) -> bytes:
    completed = subprocess.run(
        ["git", *arguments],
        cwd=repository,
        env={
            "PATH": "/usr/bin:/bin",
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_AUTHOR_DATE": "2026-01-01T00:00:00Z",
            "GIT_COMMITTER_DATE": "2026-01-01T00:00:00Z",
            "GIT_AUTHOR_NAME": "Fixture",
            "GIT_AUTHOR_EMAIL": "fixture@example.invalid",
            "GIT_COMMITTER_NAME": "Fixture",
            "GIT_COMMITTER_EMAIL": "fixture@example.invalid",
        },
        capture_output=True,
        check=False,
        timeout=10,
    )
    if completed.returncode != 0:
        raise AssertionError(f"fixture git command failed: {arguments[0]}")
    return completed.stdout


def validator(contract: str) -> jsonschema.Draft202012Validator:
    schema = json.loads((CONTRACTS / contract).read_text(encoding="utf-8"))
    return jsonschema.Draft202012Validator(
        schema, format_checker=jsonschema.FormatChecker()
    )


def canonical_hash(document: dict, field: str) -> str:
    without_hash = dict(document)
    supplied = without_hash.pop(field)
    canonical = json.dumps(
        without_hash, sort_keys=True, separators=(",", ":"), ensure_ascii=False
    ).encode("utf-8")
    expected = hashlib.sha256(canonical).hexdigest()
    if supplied != expected:
        raise AssertionError(f"{field} mismatch: expected {expected}, found {supplied}")
    return expected


def validate_trajectory(path: Path, run_id: str, candidate: str) -> None:
    document = json.loads(path.read_text(encoding="utf-8"))
    validator("trajectory.v1.json").validate(document)
    if document["run_id"] != run_id or document["candidate_revision"] != candidate:
        raise AssertionError(f"trajectory identity drift in {path.name}")
    canonical_hash(document, "content_hash")
    for artifact in document["artifacts"]:
        artifact_path = path.parent / artifact["path"]
        if hashlib.sha256(artifact_path.read_bytes()).hexdigest() != artifact["sha256"]:
            raise AssertionError(f"artifact hash mismatch in {path.name}")


def event_hash(document: dict) -> str:
    ordered = {
        "schema_version": document["schema_version"],
        "event_id": document["event_id"],
        "run_id": document["run_id"],
        "sequence": document["sequence"],
        "type": document["type"],
        "occurred_at": document["occurred_at"],
        "actor": document["actor"],
        "request_id": document["request_id"],
        "data": document["data"],
        "base_revision": document["base_revision"],
        "candidate_revision": document["candidate_revision"],
        "previous_hash": document["previous_hash"],
    }
    canonical = json.dumps(ordered, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    return hashlib.sha256(canonical).hexdigest()


def verify_event_chain(database: Path, run_id: str) -> list[dict]:
    uri = database.resolve().as_uri() + "?mode=ro"
    with sqlite3.connect(uri, uri=True) as connection:
        rows = connection.execute(
            "SELECT event_json FROM events WHERE run_id = ? ORDER BY sequence", (run_id,)
        ).fetchall()
    documents = [json.loads(row[0]) for row in rows]
    previous = None
    for expected_sequence, document in enumerate(documents, start=1):
        validator("events.v1.json").validate(document)
        if document["sequence"] != expected_sequence:
            raise AssertionError("event sequence gap")
        if document["previous_hash"] != previous:
            raise AssertionError("event previous_hash mismatch")
        if event_hash(document) != document["event_hash"]:
            raise AssertionError(f"event hash mismatch at {document['event_id']}")
        previous = document["event_hash"]
    return documents


def validate_pack(evidence: dict) -> None:
    manifest_path = ROOT / "verification-packs" / "fixture-checks.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    validator("evaluator-pack.v1.json").validate(manifest)
    if evidence["evaluator"] != {
        "id": manifest["id"],
        "version": manifest["version"],
        "content_hash": manifest["content_hash"],
    }:
        raise AssertionError("evidence evaluator identity differs from the pinned pack")
    without_hash = dict(manifest)
    supplied = without_hash.pop("content_hash")
    canonical = json.dumps(
        without_hash, sort_keys=True, separators=(",", ":"), ensure_ascii=False
    ).encode("utf-8")
    source = (ROOT / "crates/evaluator/src/fixture_check.rs").read_bytes()
    expected = hashlib.sha256(canonical + b"\0" + source).hexdigest()
    if supplied != expected:
        raise AssertionError("fixture pack content hash does not cover its implementation")


def run_fixture(binary: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="sintera-t030-python-") as directory:
        repository = Path(directory) / "repository"
        repository.mkdir()
        git(repository, "init", "--quiet")
        (repository / "README.md").write_text("base\n", encoding="utf-8")
        git(repository, "add", "README.md")
        git(repository, "commit", "--quiet", "-m", "base")
        base = git(repository, "rev-parse", "HEAD").decode().strip()

        brief = f"Fix the fixture using {CANARY}"
        environment = os.environ.copy()
        environment["SINTERA_SECRET_TEST"] = CANARY
        completed = subprocess.run(
            [
                str(binary),
                "run",
                "--repository",
                str(repository),
                "--brief",
                brief,
                "--wait",
            ],
            cwd=ROOT,
            env=environment,
            capture_output=True,
            check=False,
            timeout=60,
        )
        if completed.returncode != 0:
            stderr = completed.stderr.decode("utf-8", "replace").replace(CANARY, "[REDACTED]")
            raise AssertionError(f"sintera run failed with {completed.returncode}: {stderr}")
        if CANARY.encode() in completed.stdout or CANARY.encode() in completed.stderr:
            raise AssertionError("credential canary entered verified CLI output")

        run = json.loads(completed.stdout)
        validator("run.v1.json").validate(run)
        if run["state"] != "completed" or run["finished_at"] is None:
            raise AssertionError("verified run is not completed with finished_at")
        if run["base_revision"] != base or CANARY in run["brief"]:
            raise AssertionError("verified run base identity or redaction is invalid")
        run_id = run["id"]
        candidate = run["candidate_revision"]
        if git(repository, "rev-parse", candidate).decode().strip() != candidate:
            raise AssertionError("candidate is absent from the fixture Git object database")
        worktree = Path(run["worktree_path"])
        if git(worktree, "rev-parse", "HEAD").decode().strip() != candidate:
            raise AssertionError("verified worktree HEAD differs from the candidate")
        candidate_file = git(repository, "show", f"{candidate}:FIXTURE.md")
        if CANARY.encode() in candidate_file:
            raise AssertionError("credential canary entered the candidate commit")

        artifacts = repository / ".sintera" / "artifacts" / run_id
        evidence_path = artifacts / "evidence.json"
        evidence = json.loads(evidence_path.read_text(encoding="utf-8"))
        validator("evidence-bundle.v1.json").validate(evidence)
        if stat.S_IMODE(evidence_path.stat().st_mode) & 0o222:
            raise AssertionError("evidence.json retained write permission")
        for field in ("run_id", "base_revision", "candidate_revision"):
            expected = run_id if field == "run_id" else run[field]
            if evidence[field] != expected:
                raise AssertionError(f"evidence {field} drift")
        if evidence["terminal_state"] != "completed":
            raise AssertionError("passed gates did not produce completed evidence")
        canonical_hash(evidence, "content_hash")
        for check in evidence["checks"]:
            if check["candidate_revision"] != candidate or check["status"] != "passed":
                raise AssertionError("check candidate/status drift")
            canonical_hash(check, "content_hash")
        review = evidence["review"]
        if review["candidate_revision"] != candidate or review["decision"] != "approved":
            raise AssertionError("review candidate/decision drift")
        canonical_hash(review, "content_hash")
        validate_pack(evidence)

        expected_artifacts = {
            "patch.diff",
            "trajectory-plan.json",
            "trajectory-implement.json",
            "trajectory-review.json",
        }
        declared = {artifact["path"]: artifact["sha256"] for artifact in evidence["artifacts"]}
        if set(declared) != expected_artifacts:
            raise AssertionError("evidence does not declare the complete fixture artifact set")
        for name, supplied in declared.items():
            actual = hashlib.sha256((artifacts / name).read_bytes()).hexdigest()
            if actual != supplied:
                raise AssertionError(f"evidence artifact hash mismatch: {name}")
        for name in sorted(expected_artifacts - {"patch.diff"}):
            validate_trajectory(artifacts / name, run_id, candidate)

        events = verify_event_chain(repository / ".sintera" / "sintera.db", run_id)
        terminal = [
            event
            for event in events
            if event["type"] in {"verification.completed", "verification.failed"}
        ]
        if len(terminal) != 1 or terminal[0]["type"] != "verification.completed":
            raise AssertionError("run does not have exactly one completed verification event")
        final = terminal[0]
        if final["candidate_revision"] != candidate:
            raise AssertionError("terminal event candidate drift")
        if final["data"]["evidence"] != evidence:
            raise AssertionError("terminal event and evidence.json differ")
        if final["data"]["evidence_content_hash"] != evidence["content_hash"]:
            raise AssertionError("terminal event evidence hash drift")
        expected_recovery = [
            {
                "event_id": event["event_id"],
                "event_type": event["type"],
                "event_hash": event["event_hash"],
            }
            for event in events
            if event["sequence"] <= final["sequence"]
            and (event["type"].startswith("recovery.") or event["type"] == "result.late_rejected")
        ]
        if evidence["recovery_events"] != expected_recovery:
            raise AssertionError("evidence recovery references differ from the event chain")

        paths = [artifacts / name for name in expected_artifacts]
        paths.extend(
            path
            for path in [
                evidence_path,
                repository / ".sintera" / "sintera.db",
                repository / ".sintera" / "sintera.db-wal",
            ]
            if path.exists()
        )
        for path in paths:
            if CANARY.encode() in path.read_bytes():
                raise AssertionError(f"credential canary persisted in {path.name}")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    arguments = parser.parse_args()
    binary = arguments.binary.resolve()
    if not binary.is_file():
        parser.error(f"binary does not exist: {binary}")
    run_fixture(binary)
    print(
        "T030 verification passed: run/evidence schemas, event chain, candidate, "
        "artifact hashes, terminal decision, and redaction validated"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
