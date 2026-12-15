# ToolSeal

**A lockfile for MCP server capabilities.**

ToolSeal fingerprints an MCP server's declared tool catalog and detects capability drift before a client accepts a changed declaration.

![ToolSeal detects MCP capability drift](assets/gallery-drift.svg)

## Current scope

ToolSeal v0.1 works from a saved MCP `tools/list` catalog. Live MCP transport is intentionally deferred until the lockfile and verification workflow are stable.

Accepted input shapes:

- a raw JSON tool array;
- a `tools/list` result containing `{ "tools": [...] }`;
- a JSON-RPC response containing `{ "result": { "tools": [...] } }`.

## Install

```bash
cargo install --git https://github.com/tuan908/toolseal --tag v0.1.0
toolseal --version
```

Or from a clone:

```bash
cargo install --path .
```

## Quickstart

```bash
toolseal lock examples/catalog.json
toolseal verify examples/catalog.json
```

The second command should report:

```text
✓ 2 declared capabilities verified
```

Now verify a catalog with one added tool and one changed description:

```bash
toolseal verify examples/changed-catalog.json
```

ToolSeal exits with status `2` for capability drift and reports:

```text
✗ Capability drift detected
Added:
+ delete_file
Changed:
~ read_file (description)
```

Inspect without writing a lockfile:

```bash
toolseal inspect examples/catalog.json
```

Show only the human-readable diff against `toolseal.lock`:

```bash
toolseal diff examples/changed-catalog.json
```

Use a non-default lockfile with `--lock <path>`, or verify a known fingerprint directly with `--expected sha256:<digest>`.

## What ToolSeal catches

Given a committed `toolseal.lock`, ToolSeal reports declared capability drift such as:

```text
Added:
+ delete_file
Removed:
- search
Changed:
~ read_file (description, inputSchema)
```

`verify` exits `2` on drift, so the same workflow can gate CI:

```bash
toolseal verify tools-list.json
```

ToolSeal intentionally works on saved `tools/list` data in v0.1. Live MCP transport is a later integration; the lockfile/fingerprint format does not depend on a particular MCP SDK.

## Lockfile

`toolseal lock` writes `toolseal.lock` with:

- lockfile version;
- fingerprint format (`toolseal/catalog/v1`);
- SHA-256 fingerprint;
- normalized tool count;
- normalized declared tool snapshot used for human-readable diffs.

Tool order and JSON object-key order do not affect the fingerprint.

## Security boundary

ToolSeal detects changes to an MCP server's **declared** tools and schemas. It does not prove that the server binary is safe, that implementations match declarations, or that runtime behavior is honest.

See [THREAT_MODEL.md](./THREAT_MODEL.md) and [SECURITY.md](./SECURITY.md).

## Specification and contributing

- [Catalog and lockfile specification](./SPEC.md)
- [Contributing](./CONTRIBUTING.md)
- [Release notes](./RELEASE_NOTES_v0.1.0.md)

Workspace MCP is the first real integration and exposes an additive ToolSeal fingerprint without changing its legacy catalog identity. Blockchain registries, reputation, execution receipts, policy engines, and multi-chain abstractions remain outside the core MVP.

See [BENCHMARKS.md](BENCHMARKS.md) to reproduce the speed and memory measurements.

Without `--expected`, `verify` can parse the catalog while it validates the
lock when both inputs are regular files of at least 8 MiB and more than one
CPU is available. Set `TOOLSEAL_VERIFY_SERIAL=1` to use one thread.

Library callers that verify several catalogs against the same immutable
`ToolSealLock` can use `PreparedLock::new(&lock)` once and call
`prepared.verify(&observed)` for each catalog.
