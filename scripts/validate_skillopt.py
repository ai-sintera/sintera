#!/usr/bin/env python3
"""Independent runtime oracle for SkillOpt experiments and decision evidence."""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile

import jsonschema


ROOT = Path(__file__).resolve().parents[1]
CANARY = "credential-canary-value"
MODES = (
    "improving",
    "regressed",
    "tied",
    "unchanged",
    "malformed",
    "timeout",
    "no-change",
    "insufficient",
)
EXPECTED_REASONS = {
    "regressed": "held_out_regression",
    "tied": "tied_held_out_score",
    "unchanged": "unchanged_candidate",
    "malformed": "adapter_contract_validation_failed",
    "timeout": "adapter_process_timeout",
    "no-change": "adapter_no_change",
    "insufficient": "insufficient_held_out_data",
}


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()


def sha256(value):
    return hashlib.sha256(value).hexdigest()


def verify_document_hash(document, label):
    value = copy.deepcopy(document)
    supplied = value.pop("content_hash")
    expected = sha256(canonical(value))
    assert supplied == expected, f"{label} hash mismatch: {supplied} != {expected}"


def validator(name):
    schema = json.loads((ROOT / "specs/001-mvp/contracts" / name).read_text(encoding="utf-8"))
    return jsonschema.Draft202012Validator(schema, format_checker=jsonschema.FormatChecker())


VALIDATORS = {
    "manifest": validator("skill-manifest.v1.json"),
    "benchmark": validator("skill-benchmark.v1.json"),
    "evidence": validator("skillopt-evidence.v1.json"),
}


def score(content, cases):
    if not cases:
        return 0.0
    passed = sum(
        1
        for case in cases
        if case["required_text"] in content
        and (not case["forbidden_text"] or case["forbidden_text"] not in content)
    )
    return passed / len(cases)


def expected_failures(baseline, candidate, benchmark):
    failures = []
    if baseline is None:
        failures.append("missing_baseline")
    elif baseline["content_hash"] == candidate["content_hash"]:
        failures.append("unchanged_candidate")
    if len(benchmark["held_out"]["cases"]) < benchmark["held_out"]["minimum_cases"]:
        failures.append("insufficient_held_out_data")
    if baseline is not None:
        baseline_training = score(baseline["content"], benchmark["training"]["cases"])
        candidate_training = score(candidate["content"], benchmark["training"]["cases"])
        baseline_held = score(baseline["content"], benchmark["held_out"]["cases"])
        candidate_held = score(candidate["content"], benchmark["held_out"]["cases"])
        if candidate_training < baseline_training:
            failures.append("training_regression")
        if candidate_held < baseline_held:
            failures.append("held_out_regression")
        elif candidate_held == baseline_held and benchmark["minimum_improvement"] == 0.0:
            failures.append("tied_held_out_score")
        elif candidate_held <= baseline_held + benchmark["minimum_improvement"]:
            failures.append("insufficient_improvement")
    return sorted(set(failures))


def run(arguments, cwd=None, expected=0):
    env = os.environ.copy()
    env["SINTERA_SECRET_ORACLE"] = CANARY
    env["SINTERA_SKILLOPT_TEST_CANARY"] = CANARY
    completed = subprocess.run(
        [str(argument) for argument in arguments],
        cwd=cwd,
        env=env,
        capture_output=True,
        timeout=20,
        check=False,
    )
    stdout = completed.stdout.decode("utf-8")
    stderr = completed.stderr.decode("utf-8")
    assert CANARY not in stdout and CANARY not in stderr, "credential canary appeared in command output"
    assert completed.returncode == expected, (
        f"command {arguments} returned {completed.returncode}, expected {expected}: {stderr}"
    )
    return stdout, stderr


def read_documents(connection, table):
    return [json.loads(row[0]) for row in connection.execute(f"SELECT document FROM {table}")]


def verify_registry(meta, fixture_binary):
    mode = meta["mode"]
    root = Path(meta["staging_root"])
    database = root / ".sintera/sintera.db"
    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    connection.execute("PRAGMA query_only = ON")
    assert connection.execute("PRAGMA user_version").fetchone()[0] == 2
    skills = read_documents(connection, "skills")
    versions = {item["version_id"]: item for item in read_documents(connection, "skill_versions")}
    experiments = {item["id"]: item for item in read_documents(connection, "experiments")}
    decisions = read_documents(connection, "skill_decisions")
    assert len(skills) == 1
    skill = skills[0]
    baseline = versions[meta["baseline_version_id"]]
    experiment = experiments[meta["experiment_id"]]
    assert skill["current_version_id"] == meta["baseline_version_id"]
    assert baseline["content_hash"] == sha256(baseline["content"].encode())
    assert baseline["content_hash"] == sha256(b"Run checks.")
    assert sum(item["status"] == "accepted" for item in versions.values()) == 1
    for version in versions.values():
        manifest = {key: value for key, value in version.items() if key != "content"}
        VALIDATORS["manifest"].validate(manifest)
        assert version["content_hash"] == sha256(version["content"].encode())
    assert experiment["state"] == ("promoted" if mode == "improving" else "rejected")
    assert len(decisions) == (2 if mode == "improving" else 1)
    if mode == "improving":
        assert sorted(item["decision"] for item in decisions) == ["promoted", "rolled_back"]
        assert versions[meta["candidate_version_id"]]["status"] == "superseded"
    else:
        assert decisions[0]["decision"] == "rejected"
        assert decisions[0]["reason_code"] == EXPECTED_REASONS[mode]
        if meta["candidate_version_id"] is not None:
            assert versions[meta["candidate_version_id"]]["status"] == "rejected"
        else:
            assert len(versions) == 1

    for decision in decisions:
        VALIDATORS["evidence"].validate(decision)
        verify_document_hash(decision, f"{mode} decision")
        assert decision["skill_id"] == meta["skill_id"]
        evaluation = decision["evaluation"]
        if evaluation is None:
            continue
        assert evaluation == experiment["evaluation"]
        verify_document_hash(evaluation, f"{mode} evaluation")
        benchmark = evaluation["benchmark"]
        VALIDATORS["benchmark"].validate(benchmark)
        verify_document_hash(benchmark, f"{mode} benchmark")
        candidate = versions[evaluation["candidate_version_id"]]
        baseline = versions[evaluation["baseline_version_id"]]
        assert candidate["content_hash"] == evaluation["candidate_content_hash"]
        assert baseline["content_hash"] == evaluation["baseline_content_hash"]
        sandbox = Path("/usr/bin/bwrap").resolve(strict=True)
        expected_process_hash = sha256(
            f"{sha256(fixture_binary.read_bytes())}:{sha256(sandbox.read_bytes())}".encode()
        )
        assert evaluation["optimizer"]["process_hash"] == expected_process_hash
        assert evaluation["training_bundle_hash"] == sha256((root / "training.json").read_bytes())
        assert benchmark["training"]["manifest_hash"] == evaluation["training_bundle_hash"]
        assert benchmark["held_out"]["manifest_hash"] == sha256(canonical(benchmark["held_out"]["cases"]))
        assert benchmark["seed"] == 42
        assert benchmark["evaluator"]["content_hash"] == sha256((ROOT / "crates/domain/src/skill.rs").read_bytes())
        assert evaluation["baseline_training_score"] == score(baseline["content"], benchmark["training"]["cases"])
        assert evaluation["candidate_training_score"] == score(candidate["content"], benchmark["training"]["cases"])
        assert evaluation["baseline_held_out_score"] == score(baseline["content"], benchmark["held_out"]["cases"])
        assert evaluation["candidate_held_out_score"] == score(candidate["content"], benchmark["held_out"]["cases"])
        assert evaluation["gate_failures"] == expected_failures(baseline, candidate, benchmark)
        if mode == "improving":
            assert evaluation["gate_failures"] == []
        else:
            assert EXPECTED_REASONS[mode] in evaluation["gate_failures"]
    connection.close()

    # Failed writes exercise immutable database triggers without changing evidence.
    connection = sqlite3.connect(database)
    for statement in (
        "UPDATE skill_versions SET content = 'tampered'",
        "UPDATE skill_decisions SET document = '{}'",
        "DELETE FROM skill_decisions",
    ):
        try:
            connection.execute(statement)
        except sqlite3.DatabaseError:
            connection.rollback()
        else:
            raise AssertionError(f"immutable trigger allowed: {statement}")
    connection.close()
    for path in (database, Path(f"{database}-wal"), Path(f"{database}-shm")):
        if path.exists():
            assert CANARY.encode() not in path.read_bytes(), f"credential canary in {path}"
    return len(decisions)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path, help="sintera CLI binary")
    parser.add_argument("--fixture-binary", required=True, type=Path, help="SkillOpt orchestration fixture")
    arguments = parser.parse_args()
    binary = arguments.binary.resolve(strict=True)
    fixture_binary = arguments.fixture_binary.resolve(strict=True)
    decision_count = 0
    for mode in MODES:
        with tempfile.TemporaryDirectory(prefix=f"sintera-skillopt-{mode}-") as directory:
            root = Path(directory)
            stdout, _ = run([fixture_binary, "orchestrate", root, mode], expected=0)
            meta = json.loads(stdout)
            assert meta["mode"] == mode
            assert Path(meta["staging_root"]).resolve() == root.resolve()
            assert Path(meta["optimizer_executable"]).resolve() == fixture_binary
            assert meta["experiment_state"] == ("validating" if mode == "improving" else "rejected")
            if mode == "improving":
                promoted_stdout, _ = run([binary, "skill", "promote", meta["experiment_id"], "--json"], cwd=root)
                promoted = json.loads(promoted_stdout)
                VALIDATORS["manifest"].validate(promoted)
                assert promoted["status"] == "accepted"
                rollback_stdout, _ = run(
                    [
                        binary,
                        "skill",
                        "rollback",
                        meta["skill_id"],
                        "--to",
                        meta["baseline_version_id"],
                        "--json",
                    ],
                    cwd=root,
                )
                restored = json.loads(rollback_stdout)
                VALIDATORS["manifest"].validate(restored)
                assert restored["content_hash"] == sha256(b"Run checks.")
                # A stale repeated promotion after rollback fails without another decision.
                run([binary, "skill", "promote", meta["experiment_id"], "--json"], cwd=root, expected=4)
            else:
                run([binary, "skill", "promote", meta["experiment_id"], "--json"], cwd=root, expected=4)
            decision_count += verify_registry(meta, fixture_binary)
            print(f"PASS {mode}: experiment, adapter, independent gate, and decision replay")
    assert decision_count == 9, decision_count
    print(f"SkillOpt validation passed: {len(MODES)} modes and {decision_count} immutable decisions")


if __name__ == "__main__":
    main()
