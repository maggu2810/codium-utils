# 0002 — TUI framework: ratatui + crossterm

- Status: Accepted
- Date: 2026-12-03

## Context
We need lists, filtering, a detail pane, dialogs and progress display.

## Options
- **ratatui + crossterm** — de-facto standard, actively maintained,
  immediate-mode rendering, `TestBackend` for snapshot tests. We write
  our own small state/event loop.
- **cursive** — retained-mode widgets, dialogs built in; smaller
  community, less flexible layout.
- **Plain prompts** (`inquire`/`dialoguer`) — simplest, but no
  persistent list/detail view.

## Decision
ratatui with the crossterm backend; an Elm-like structure
(`State`, `Message`, `update`, `view`). Long-running `codium` calls run on
a worker thread and report via a channel; no async runtime needed.

## Consequences
Some boilerplate for dialogs/inputs (may use `tui-input` or similar small
widget crates).
