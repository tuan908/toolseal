# Changelog

## Unreleased

- Add `toolseal/catalog/v1` deterministic MCP tool-catalog fingerprinting.
- Normalize tool ordering before hashing.
- Add `toolseal.lock` v1 with a normalized declared-tool snapshot.
- Add `lock`, `inspect`, `verify`, and `diff` CLI workflows.
- Accept raw tool arrays, `tools/list` results, and JSON-RPC `result.tools` inputs.
- Report added, removed, and changed declared tools on drift.
- Integrate Workspace MCP as the first real consumer with additive ToolSeal metadata while preserving its legacy catalog fingerprint.
- Validate `cargo install --path crates/toolseal` from an isolated install root.
- Add standard CLI version output via `toolseal --version`.
- Document the v1 threat model and shipping plan.
