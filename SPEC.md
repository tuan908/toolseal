# ToolSeal catalog and lockfile specification

Status: v0.1 / `toolseal/catalog/v1`

## Scope

ToolSeal fingerprints an MCP server's declared `tools/list` catalog. It detects declaration drift; it is not binary attestation and does not prove runtime behavior.

## Catalog fingerprint

For `toolseal/catalog/v1`:

1. Parse the declared tool list.
2. Require every tool to contain a string `name`.
3. Reject duplicate tool names.
4. Canonicalize every JSON object by recursively sorting object keys lexicographically.
5. Sort the top-level tool array lexicographically by tool `name`.
6. Wrap the normalized tools as:

```json
{
  "format": "toolseal/catalog/v1",
  "tools": []
}
```

7. Canonicalize the envelope.
8. Serialize it as compact JSON.
9. Compute SHA-256 over the serialized UTF-8 bytes.
10. Expose the digest as `sha256:<64 lowercase hex characters>`.

Array order inside individual tool declarations is preserved. ToolSeal v1 does not try to infer semantic equivalence between differently ordered schema arrays.

## Lockfile v1

`toolseal lock` writes JSON with these fields:

```json
{
  "lockVersion": 1,
  "catalogFormat": "toolseal/catalog/v1",
  "fingerprint": "sha256:<digest>",
  "toolCount": 2,
  "tools": []
}
```

The normalized tool snapshot is intentionally stored in the lockfile so `verify` and `diff` can report human-readable declaration changes without contacting a registry.

A lockfile is invalid when its version/format is unsupported, its `toolCount` disagrees with the snapshot, the snapshot is not normalized, or recomputing the snapshot fingerprint does not reproduce `fingerprint`.

## Exit codes

- `0`: command succeeded; for `verify`/`diff`, no capability drift.
- `1`: invalid input, malformed catalog/lockfile, I/O error, or other command failure.
- `2`: valid input but declared capability drift was detected.

## Compatibility

The fingerprint format is explicitly versioned. A future normalization rule must use a new catalog format identifier rather than silently changing `toolseal/catalog/v1`.
