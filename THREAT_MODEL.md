# ToolSeal threat model

## What ToolSeal v1 establishes

Given the same declared MCP tool catalog, ToolSeal produces the same versioned fingerprint regardless of tool-list ordering or JSON object-key ordering.

A fingerprint mismatch shows that the observed declared catalog differs from the expected declaration.

## What ToolSeal v1 does not establish

ToolSeal does not prove:

- that the server binary is trustworthy;
- that a tool implementation matches its declared schema or description;
- that a server will behave honestly after verification;
- that an execution result is correct;
- that the machine or transport is uncompromised.

Those are separate trust problems and are outside the core MVP.
