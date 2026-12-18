# AGENTS.md

Guidance for AI coding agents (and humans) working on **codium-utils**.

## What this project is

A terminal application, written in Rust, to manage
[VSCodium](https://vscodium.com/) extensions: list installed extensions,
install / remove / update them, replace deprecated extensions by their
successors, and install curated **bundles** (Markdown, C++, CMake, …).
Knowledge about extensions lives in a hand-maintained **catalog** file
read by the tool.

It replaces the Bash script `codium-setup` (formerly in `obsolete/`, see
[docs/migration.md](docs/migration.md) and the git history).

## Current phase: IMPLEMENTATION

- Implementation was approved on 2026-12-03; progress is tracked in
  [docs/roadmap.md](docs/roadmap.md) (mark milestones done there).
- Commit autonomously after each coherent, green step
  (`cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`),
  always with `git commit -s`.
- New design decisions get an ADR in `docs/decisions/`; open points go
  into `docs/open-questions.md` with a proposal.

## Repository layout

| Path | Content |
|---|---|
| `src/` | library (all logic) and thin binary `main.rs`; module overview in [docs/architecture.md](docs/architecture.md) |
| `catalog/catalog.toml` | default catalog, embedded into the binary |
| `catalog/catalog.schema.json` | generated JSON Schema; refresh with `UPDATE_SCHEMA=1 cargo test` |
| `patches/webview-find/` | patch for VSCodium itself (search in webviews), independent of the tool |
| `docs/` | design documentation (see below) |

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
| [docs/catalog-review.md](docs/catalog-review.md) | Reviews of the catalog content (availability, maintenance, alternatives) |
| [docs/markdown.md](docs/markdown.md) | Markdown in VSCodium: previews and editor compared, TOC, search |
| [patches/webview-find/README.md](patches/webview-find/README.md) | Webview search patch: cause, usage, pitfalls, tested versions |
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
- Code conventions:
  - Rust stable, edition 2024, `cargo fmt` and `cargo clippy -- -D warnings`
    clean, `cargo test` passing before a change is considered done.
  - No `unwrap()`/`expect()` outside tests (enforced by clippy lints);
    use `anyhow` in the binary layer and `thiserror` in library modules.
  - Every call to the `codium` executable goes through one backend module
    (see [docs/architecture.md](docs/architecture.md)) so it can be mocked
    in tests.
  - The webview patch must never modify VSCodium's `product.json` (RPM
    `noreplace` config file, see
    [its README](patches/webview-find/README.md#things-to-know)).
  - Changes to the catalog schema must update
    [docs/catalog-format.md](docs/catalog-format.md) in the same change.
  - User-visible changes (commands, options, key bindings) must update
    [docs/user-interface.md](docs/user-interface.md), the complete
    reference, in the same change. `README.md` is an overview that links
    there; extend it only for things a new user needs to get started.
