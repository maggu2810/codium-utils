# AGENTS.md

Guidance for AI coding agents (and humans) working on **codium-utils**.

## What this project is

A terminal application, written in Rust, to manage
[VSCodium](https://vscodium.com/) extensions: list installed extensions,
install / remove / update them, replace deprecated extensions by their
successors, and install curated **bundles** (Markdown, C++, CMake, …).
Knowledge about extensions lives in a hand-maintained **catalog** file
read by the tool.

It replaces the Bash script [`obsolete/codium-setup`](obsolete/codium-setup),
which will be deleted once its content has been migrated into the catalog.

## Current phase: PLANNING (complete, awaiting "go")

- **Do not write implementation code** (no `Cargo.toml`, no `src/`) until the
  user has given an explicit "go" for implementation.
- During planning, work happens in `docs/`: refine requirements, record
  decisions, resolve open questions.
- When a decision is made, update the matching ADR in `docs/decisions/`
  (status `Proposed` → `Accepted`) and remove the item from
  `docs/open-questions.md`.

## Documentation map

Read the documents relevant to your task before changing anything.

| Document | Content |
|---|---|
| [docs/requirements.md](docs/requirements.md) | Goals, non-goals, functional and non-functional requirements |
| [docs/architecture.md](docs/architecture.md) | Module structure, data flow, plan/apply model, external interfaces |
| [docs/catalog-format.md](docs/catalog-format.md) | Schema of the extension catalog and bundles, with examples |
| [docs/user-interface.md](docs/user-interface.md) | TUI layout, key bindings, CLI subcommands |
| [docs/roadmap.md](docs/roadmap.md) | Milestones and their scope |
| [docs/migration.md](docs/migration.md) | How the old script maps onto catalog entries and bundles |
| [docs/open-questions.md](docs/open-questions.md) | Questions that still need a user decision |
| [docs/decisions/](docs/decisions/README.md) | Architecture Decision Records (ADRs) |

New documents go into `docs/` and must be linked from this table (or from a
document linked here), so that everything is reachable from `AGENTS.md`.

## Conventions

- License: `MIT OR Apache-2.0`
  ([ADR 0008](docs/decisions/0008-license.md)). Every commit is signed off
  (`git commit -s`, Developer Certificate of Origin).
- Documentation: English, Markdown, lines ≲ 80 columns for readable diffs.
- ADRs: one file per decision, `docs/decisions/NNNN-short-title.md`, using
  the template in [docs/decisions/README.md](docs/decisions/README.md).
  Never rewrite an accepted ADR's decision; supersede it with a new one.
- Code conventions (apply once implementation starts):
  - Rust stable, edition 2024, `cargo fmt` and `cargo clippy -- -D warnings`
    clean, `cargo test` passing before a change is considered done.
  - No `unwrap()`/`expect()` outside tests and provably infallible cases;
    use `anyhow` in the binary layer and `thiserror` in library modules.
  - Every call to the `codium` executable goes through one backend module
    (see [docs/architecture.md](docs/architecture.md)) so it can be mocked
    in tests.
  - Changes to the catalog schema must update
    [docs/catalog-format.md](docs/catalog-format.md) in the same change.
