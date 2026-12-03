# 0006 — All changes go through plan → confirm → apply

- Status: Accepted
- Date: 2026-12-03

## Context
Bundles, replacements and bulk updates touch many extensions. Mistakes
should be visible before they happen; TUI and CLI should behave the same.

## Decision
User intents are turned into a `Plan` of concrete actions by a pure
planner; the plan is displayed and confirmed, then executed sequentially
(uninstalls before installs), with per-action results. CLI offers
`--dry-run` and `--yes`. See [architecture.md](../architecture.md).

## Consequences
The planner is the core of the business logic and is fully unit-testable
without `codium`. The TUI uses "mark then apply" instead of immediate
actions.
