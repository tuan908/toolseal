# Contributing

ToolSeal v0.1 is intentionally narrow. Changes should preserve the lockfile mental model and avoid expanding ToolSeal into a runtime policy engine, sandbox, agent identity system, or general MCP gateway.

## Development

```bash
cargo test
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
```

Run the user-facing demo:

```bash
./scripts/launch-demo.sh
```

Run the release gate:

```bash
./scripts/release-check.sh
```

## Compatibility changes

Changes to catalog normalization, hashing, the lockfile schema, or exit-code semantics are compatibility-sensitive. Add/update fixed test vectors and document the migration in `CHANGELOG.md` and `SPEC.md`.

## Security reports

See `SECURITY.md` for the security boundary and reporting guidance.
