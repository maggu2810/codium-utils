# 0004 — Backend: drive the `codium` CLI

- Status: Accepted
- Date: 2026-12-03

## Context
We need to list, install, uninstall and update extensions.

## Options
- **`codium` CLI** (`--list-extensions --show-versions`,
  `--install-extension`, `--uninstall-extension`, `--update-extensions`) —
  official, handles downloads, signatures, dependencies, extension packs,
  and the `extensions.json` bookkeeping. Each call starts Electron/Node
  (~0.5–1 s), output is plain text.
- **Manipulate `~/.vscode-oss/extensions` directly** (download VSIX from
  Open VSX, unpack, edit `extensions.json`) — fast, but re-implements
  internals that may change and breaks easily.

## Decision
Use the `codium` CLI for all mutations and as the authoritative inventory.
`extensions.json` may be read (read-only) for extra metadata. The
executable and `--extensions-dir` are configurable. All calls go through
the `ExtensionManager` trait so tests can use a fake.

## Consequences
Actions run sequentially; per-action latency is acceptable. Errors
(e.g. TLS failures behind Zscaler) are surfaced with stderr of `codium`.
