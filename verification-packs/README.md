# Evaluator fixtures

`fixture-checks.json` is the original evaluator-pack v1 manifest. It is valid only for the explicitly
selected deterministic fixture Run identity and is not accepted by the real evaluator-pack v2 loader.

`fixtures/rust/` and `fixtures/node/` are local project fixtures used by
`crates/evaluator/tests/real_packs.rs`. They are candidate test data, not trusted operator policy. Tests copy
them into temporary Git repositories, create a distinct candidate commit, and generate machine-specific pack
manifests in a separate trusted directory. The generated manifests pin the discovered Cargo/Node executable
bytes and the exact `fixtures/implementation.txt` source marker, then exercise test, lint, typecheck, build,
failure, redaction, and fail-closed security behavior without dependency downloads or provider calls.

Real operator packs are not portable static files because they pin absolute executable paths and their exact
hashes. At run composition, each `RunConfiguration.evaluator_packs` entry resolves from the external sibling
`evaluator-packs/<id>-<version>.json`; see `specs/002-real-local-execution/quickstart.md` for the trust and
hash rules. A pack file or source located inside the candidate repository is denied.
