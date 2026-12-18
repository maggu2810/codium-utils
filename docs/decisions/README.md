# Architecture Decision Records

One file per decision: `NNNN-short-title.md`. Status is one of
`Proposed`, `Accepted`, `Superseded by NNNN`, `Rejected`.

| ADR | Title | Status |
|---|---|---|
| [0001](0001-language-rust.md) | Implementation language: Rust | Accepted |
| [0002](0002-tui-ratatui.md) | TUI framework: ratatui + crossterm | Accepted |
| [0003](0003-catalog-format-toml.md) | Catalog format: TOML | Accepted |
| [0004](0004-backend-codium-cli.md) | Backend: drive the `codium` CLI | Accepted |
| [0005](0005-open-vsx-metadata.md) | Optional online metadata from Open VSX | Accepted |
| [0006](0006-plan-apply-model.md) | All changes go through plan → confirm → apply | Accepted |
| [0007](0007-config-and-catalog-resolution.md) | Configuration file and catalog resolution | Accepted |
| [0008](0008-license.md) | License: `MIT OR Apache-2.0` | Accepted |
| [0009](0009-settings-and-system-packages-as-hints.md) | Settings and system packages are shown, not applied | Accepted |
| [0010](0010-webview-find-patch.md) | Webview search patch lives in this repository, outside the tool | Accepted |

## Template

```markdown
# NNNN — Title

- Status: Proposed
- Date: YYYY-MM-DD

## Context
Why a decision is needed; constraints.

## Options
- A — pros / cons
- B — pros / cons

## Decision
What we chose.

## Consequences
What follows, positive and negative.
```
