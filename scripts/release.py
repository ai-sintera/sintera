#!/usr/bin/env python3
"""Validate and reproduce the single supported Sintera release artifact.

This helper deliberately has no registry or GitHub credentials. Publication is a
separate, production-only workflow stage after this command succeeds.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import datetime as dt
import gzip
import hashlib
import io
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]
SHA256_RE = re.compile(r"[0-9a-f]{64}")
SOURCE_RE = re.compile(r"[0-9a-f]{40}")


@dataclass(frozen=True)
class TagIdentity:
    tag: str
    version: str
    rehearsal: bool
    gate_failure: bool


@dataclass(frozen=True)
class ReleasePlan:
    identity: TagIdentity
    source: str
    package: str
    binary: str
    target: str
    epoch: int
    changelog: str

    @property
    def raw_name(self) -> str:
        return f"sintera-{self.identity.tag}-{self.target}"

    @property
    def archive_name(self) -> str:
        return f"{self.raw_name}.tar.gz"


def parse_tag(tag: str, workspace_version: str) -> TagIdentity:
    """Accept only the exact production tag or an explicitly non-publishing rehearsal."""
    production = f"v{workspace_version}"
    if tag == production:
        return TagIdentity(tag, workspace_version, rehearsal=False, gate_failure=False)

    match = re.fullmatch(
        rf"{re.escape(production)}-rehearsal\.([1-9][0-9]*)(\.gate-failure)?",
        tag,
    )
    if match is None:
        raise ValueError(
            f"tag {tag!r} must be {production!r} or "
            f"{production + '-rehearsal.<positive integer>[.gate-failure]'!r}"
        )
    return TagIdentity(
        tag,
        workspace_version,
        rehearsal=True,
        gate_failure=match.group(2) is not None,
    )


def extract_changelog(text: str, version: str) -> str:
    """Return one non-empty, dated Keep-a-Changelog-style version section."""
    heading = re.compile(
        rf"^## \[{re.escape(version)}\] - ([^\s]+)\s*$",
        re.MULTILINE,
    )
    matches = list(heading.finditer(text))
    if len(matches) != 1:
        raise ValueError(f"CHANGELOG.md must contain exactly one section for version {version}")

    match = matches[0]
    try:
        dt.date.fromisoformat(match.group(1))
    except ValueError as error:
        raise ValueError(f"release {version} has an invalid ISO changelog date") from error

    next_section = re.search(r"^## \[", text[match.end() :], re.MULTILINE)
    end = match.end() + next_section.start() if next_section else len(text)
    notes = text[match.end() : end].strip()
    if not notes:
        raise ValueError(f"CHANGELOG.md section for {version} is empty")
    return notes


def archive_bytes(
    *,
    binary: bytes,
    license_text: bytes,
    prefix: str,
    epoch: int,
) -> bytes:
    """Build a deterministic gzip/USTAR archive with normalized ownership and times."""
    output = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=output, mtime=epoch) as compressed:
        with tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as archive:
            for name, contents, mode in (
                ("LICENSE", license_text, 0o644),
                ("sintera", binary, 0o755),
            ):
                member = tarfile.TarInfo(f"{prefix}/{name}")
                member.size = len(contents)
                member.mode = mode
                member.mtime = epoch
                member.uid = 0
                member.gid = 0
                member.uname = ""
                member.gname = ""
                archive.addfile(member, io.BytesIO(contents))
    return output.getvalue()


def checksum_manifest(assets: dict[str, bytes]) -> str:
    """Return stable SHA-256 lines sorted by asset name."""
    return "".join(
        f"{hashlib.sha256(contents).hexdigest()}  {name}\n"
        for name, contents in sorted(assets.items())
    )


def render_release_notes(
    *,
    changelog: str,
    source: str,
    target: str,
    binary_sha256: str,
    archive_sha256: str,
) -> str:
    """Bind public notes to the immutable source and both artifact hashes."""
    if not SOURCE_RE.fullmatch(source):
        raise ValueError("source must be a full lowercase Git commit")
    for digest in (binary_sha256, archive_sha256):
        if not SHA256_RE.fullmatch(digest):
            raise ValueError("artifact digest must be lowercase SHA-256")
    return f"""{changelog}

## Release verification

- Source revision: `{source}`
- Target: `{target}`
- Binary SHA-256: `{binary_sha256}`
- Archive SHA-256: `{archive_sha256}`

This MVP artifact includes deterministic local execution, recovery, verification, and skill-promotion
behavior. Production network providers, arbitrary evaluator packs, upstream SkillOpt distribution, and
production model-quality claims remain outside its scope.
"""


def git(root: Path, *arguments: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    completed = subprocess.run(
        ["git", *arguments],
        cwd=root,
        check=False,
        capture_output=True,
        text=True,
    )
    if check and completed.returncode != 0:
        detail = completed.stderr.strip() or completed.stdout.strip()
        raise RuntimeError(f"git {' '.join(arguments)} failed: {detail}")
    return completed


def load_release_plan(tag: str, source: str) -> ReleasePlan:
    """Validate immutable source identity and release configuration before building."""
    if not SOURCE_RE.fullmatch(source):
        raise ValueError("source must be a full lowercase 40-character Git commit")

    config_path = ROOT / "release.toml"
    with config_path.open("rb") as stream:
        config = tomllib.load(stream)
    expected_keys = {"package", "binary", "target"}
    if set(config) != expected_keys:
        raise ValueError(f"release.toml keys must be exactly {sorted(expected_keys)}")
    for key in expected_keys:
        if not isinstance(config[key], str) or not re.fullmatch(r"[A-Za-z0-9_.+-]+", config[key]):
            raise ValueError(f"release.toml {key} is empty or contains unsafe characters")

    with (ROOT / "Cargo.toml").open("rb") as stream:
        cargo = tomllib.load(stream)
    workspace_version = cargo["workspace"]["package"]["version"]
    identity = parse_tag(tag, workspace_version)

    head = git(ROOT, "rev-parse", "HEAD").stdout.strip()
    tagged_source = git(ROOT, "rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}").stdout.strip()
    if head != source or tagged_source != source:
        raise ValueError(
            f"source mismatch: event={source}, checkout={head}, tag={tagged_source}"
        )
    dirty = git(ROOT, "status", "--porcelain").stdout.strip()
    if dirty:
        raise ValueError("release checkout is not clean")

    if not identity.rehearsal:
        contained = git(ROOT, "merge-base", "--is-ancestor", source, "origin/main", check=False)
        if contained.returncode != 0:
            raise ValueError("a production release source must be reachable from origin/main")

    epoch = int(git(ROOT, "show", "-s", "--format=%ct", source).stdout.strip())
    changelog = extract_changelog(
        (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"),
        identity.version,
    )
    return ReleasePlan(
        identity=identity,
        source=source,
        package=config["package"],
        binary=config["binary"],
        target=config["target"],
        epoch=epoch,
        changelog=changelog,
    )


def cargo_build(plan: ReleasePlan, target_dir: Path) -> bytes:
    """Compile once into a new target directory with deterministic path/time settings."""
    cargo = shutil.which("cargo")
    if cargo is None:
        raise RuntimeError("cargo is not available on PATH")
    target_dir.mkdir(parents=True, exist_ok=False)

    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags = [
        f"--remap-path-prefix={ROOT}=/usr/src/sintera",
        f"--remap-path-prefix={cargo_home}=/usr/local/cargo",
    ]
    env = os.environ.copy()
    env.pop("RUSTFLAGS", None)
    env.update(
        {
            "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags),
            "CARGO_INCREMENTAL": "0",
            "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "1",
            "CARGO_PROFILE_RELEASE_DEBUG": "0",
            "CARGO_PROFILE_RELEASE_INCREMENTAL": "false",
            "CARGO_PROFILE_RELEASE_STRIP": "symbols",
            "CARGO_TERM_COLOR": "never",
            "LC_ALL": "C",
            "SOURCE_DATE_EPOCH": str(plan.epoch),
            "TZ": "UTC",
            "ZERO_AR_DATE": "1",
        }
    )
    subprocess.run(
        [
            cargo,
            "build",
            "--release",
            "--locked",
            "--package",
            plan.package,
            "--target",
            plan.target,
            "--target-dir",
            str(target_dir),
        ],
        cwd=ROOT,
        env=env,
        check=True,
    )
    binary_path = target_dir / plan.target / "release" / plan.binary
    if not binary_path.is_file():
        raise RuntimeError(f"expected release binary was not produced: {binary_path}")
    return binary_path.read_bytes()


def rehearse_release(plan: ReleasePlan, output: Path) -> dict[str, str]:
    """Build twice and emit assets only when raw bytes and archives both reproduce."""
    output = output.resolve()
    if output == ROOT or ROOT in output.parents:
        raise ValueError("release output must be outside the source checkout")
    if output.exists():
        raise ValueError(f"release output already exists: {output}")
    build_root = output.parent / f"{output.name}-build"
    if build_root.exists():
        raise ValueError(f"release build root already exists: {build_root}")
    build_root.mkdir(parents=True)
    output.mkdir(parents=True)

    binaries: list[bytes] = []
    archives: list[bytes] = []
    license_text = (ROOT / "LICENSE").read_bytes()
    for attempt in ("first", "second"):
        binary = cargo_build(plan, build_root / attempt)
        binaries.append(binary)
        archives.append(
            archive_bytes(
                binary=binary,
                license_text=license_text,
                prefix=plan.raw_name,
                epoch=plan.epoch,
            )
        )

    binary_hashes = [hashlib.sha256(binary).hexdigest() for binary in binaries]
    archive_hashes = [hashlib.sha256(archive).hexdigest() for archive in archives]
    if len(set(binary_hashes)) != 1 or len(set(archive_hashes)) != 1:
        raise RuntimeError(
            "release is not reproducible: "
            f"binary hashes={binary_hashes}, archive hashes={archive_hashes}"
        )
    if archives[0] != archives[1]:
        raise RuntimeError("release archives have matching hashes but different bytes")

    assets = {
        plan.raw_name: binaries[0],
        plan.archive_name: archives[0],
    }
    (output / plan.raw_name).write_bytes(binaries[0])
    (output / plan.raw_name).chmod(0o755)
    (output / plan.archive_name).write_bytes(archives[0])
    (output / "SHA256SUMS").write_text(checksum_manifest(assets), encoding="utf-8")
    (output / "SOURCE_REVISION").write_text(f"{plan.source}\n", encoding="ascii")
    notes = render_release_notes(
        changelog=plan.changelog,
        source=plan.source,
        target=plan.target,
        binary_sha256=binary_hashes[0],
        archive_sha256=archive_hashes[0],
    )
    (output / "RELEASE_NOTES.md").write_text(notes, encoding="utf-8")

    summary = (
        f"## Release rehearsal: {plan.identity.tag}\n\n"
        f"- Source: `{plan.source}`\n"
        f"- Target: `{plan.target}`\n"
        f"- Binary SHA-256: `{binary_hashes[0]}`\n"
        f"- Archive SHA-256: `{archive_hashes[0]}`\n"
        f"- Rehearsal only: `{str(plan.identity.rehearsal).lower()}`\n"
    )
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary_path:
        with Path(summary_path).open("a", encoding="utf-8") as stream:
            stream.write(summary)
    print(summary, end="")
    return {
        "binary_sha256": binary_hashes[0],
        "archive_sha256": archive_hashes[0],
        "source_revision": plan.source,
    }


def write_metadata(plan: ReleasePlan, output: Path) -> None:
    values = {
        "tag": plan.identity.tag,
        "version": plan.identity.version,
        "target": plan.target,
        "source_revision": plan.source,
        "rehearsal": str(plan.identity.rehearsal).lower(),
        "gate_failure": str(plan.identity.gate_failure).lower(),
    }
    with output.open("a", encoding="utf-8") as stream:
        for key, value in values.items():
            stream.write(f"{key}={value}\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    for command in ("metadata", "rehearse"):
        subparser = subparsers.add_parser(command)
        subparser.add_argument("--tag", required=True)
        subparser.add_argument("--source", required=True)
        subparser.add_argument("--output", required=True, type=Path)
    arguments = parser.parse_args(argv)

    try:
        plan = load_release_plan(arguments.tag, arguments.source)
        if arguments.command == "metadata":
            write_metadata(plan, arguments.output)
        else:
            rehearse_release(plan, arguments.output)
    except (OSError, RuntimeError, ValueError, subprocess.CalledProcessError) as error:
        print(f"release: error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
