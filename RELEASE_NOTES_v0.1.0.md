# ToolSeal v0.1.0

First public release of ToolSeal: **a lockfile for MCP server capabilities**.

## Included

- deterministic `toolseal/catalog/v1` fingerprints for MCP `tools/list` catalogs;
- `toolseal.lock` v1 with normalized declared-tool snapshots;
- `lock`, `inspect`, `verify`, and `diff` CLI commands;
- human-readable added, removed, and changed capability output;
- CI-friendly exit code `2` for capability drift;
- raw tool arrays, `tools/list` results, and JSON-RPC `result.tools` input support;
- a fixed interoperability hash vector;
- explicit threat-model and security-boundary documentation;
- Workspace MCP as the first real integration.

## Not included

ToolSeal v0.1 is not a sandbox, binary attestation system, runtime execution monitor, policy engine, reputation network, agent identity platform, or blockchain protocol.
