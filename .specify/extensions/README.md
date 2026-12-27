# Spec Kit extension boundary

No extension is installed in this repository. In particular, the future `sintera-sdd` directory is
not an installable package yet and is intentionally absent; an empty or documentation-only extension
manifest would falsely advertise executable capabilities to Spec Kit.

The future extension owns namespaced commands, validation gates, reviewed scripts, and explicitly
configured lifecycle hooks. The separate future preset owns stable templates and methodology. Their
exact versions, immutable sources, archive hashes, installation procedure, and activation gates are
defined in `docs/sdd-bootstrap.md`.

The active configuration is `../extensions.yml`. Its `installed` list is empty and it defines no
Sintera hooks. Project-local templates remain in `../templates/overrides/` and take precedence over
future preset or extension template contributions.
