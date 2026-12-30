#!/usr/bin/env python3
"""Execute the T020 CLI fixture and independently validate its persisted contracts."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

import jsonschema


ROOT = Path(__file__).resolve().parents[1]
CONTRACTS = ROOT / "specs" / "001-mvp" / "contracts"
CANARY = "sintera-python-fixture-credential-62a1f09c"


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


def validate_trajectory(path: Path, run_id: str, candidate: str) -> None:
    document = json.loads(path.read_text(encoding="utf-8"))
    validator("trajectory.v1.json").validate(document)
    if document["run_id"] != run_id or document["candidate_revision"] != candidate:
        raise AssertionError(f"trajectory identity drift in {path.name}")

    supplied_hash = document["content_hash"]
    without_hash = {key: value for key, value in document.items() if key != "content_hash"}
    canonical = json.dumps(
        without_hash, sort_keys=True, separators=(",", ":"), ensure_ascii=False
    ).encode("utf-8")
    if hashlib.sha256(canonical).hexdigest() != supplied_hash:
        raise AssertionError(f"trajectory content_hash mismatch in {path.name}")

    for artifact in document["artifacts"]:
        artifact_path = path.parent / artifact["path"]
        if hashlib.sha256(artifact_path.read_bytes()).hexdigest() != artifact["sha256"]:
            raise AssertionError(f"artifact hash mismatch in {path.name}")


def run_fixture(binary: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="sintera-t020-python-") as directory:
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
                "execute",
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
            timeout=30,
        )
        if completed.returncode != 0:
            stderr = completed.stderr.decode("utf-8", "replace").replace(CANARY, "[REDACTED]")
            raise AssertionError(f"sintera execute failed with {completed.returncode}: {stderr}")
        if CANARY.encode() in completed.stdout or CANARY.encode() in completed.stderr:
            raise AssertionError("credential canary entered CLI output")

        run = json.loads(completed.stdout)
        validator("run.v1.json").validate(run)
        if run["state"] != "verifying" or run["finished_at"] is not None:
            raise AssertionError("T020 execution must stop in verifying without finished_at")
        if run["base_revision"] != base or CANARY in run["brief"]:
            raise AssertionError("run base identity or brief redaction is invalid")
        run_id = run["id"]
        candidate = run["candidate_revision"]
        if git(repository, "rev-parse", candidate).decode().strip() != candidate:
            raise AssertionError("candidate is not a full revision in the fixture object database")
        candidate_file = git(repository, "show", f"{candidate}:FIXTURE.md")
        if CANARY.encode() in candidate_file:
            raise AssertionError("credential canary entered the candidate commit")

        artifacts = repository / ".sintera" / "artifacts" / run_id
        trajectories = sorted(artifacts.glob("trajectory-*.json"))
        if len(trajectories) != 3:
            raise AssertionError(f"expected three trajectories, found {len(trajectories)}")
        for trajectory in trajectories:
            validate_trajectory(trajectory, run_id, candidate)
        for path in [*artifacts.iterdir(), repository / ".sintera" / "sintera.db"]:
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
    print("T020 fixture passed: run.v1, 3 trajectory.v1 documents, hashes, and redaction validated")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
