# Roadmap

Status: **agreed** (2026-12-03). Implementation approved 2026-12-03.

## M0 — Planning (done 2026-12-03)

- Requirements, architecture, catalog schema, UI concept documented.
- All [open questions](open-questions.md) answered, ADRs accepted.

## M1 — Core + CLI (done 2026-12-03)

- Cargo project (`codium-setup`), licence files, `README.md` with
  contribution clause ([ADR 0008](decisions/0008-license.md)),
  lint/test setup.
- `config.toml` loading and option precedence.
- Catalog raw types, domain model, validation, `catalog check|path|default`.
- `system_packages` selection for the current OS/distribution.
- Backend `CodiumCli` + `FakeBackend`.
- Inventory and planner.
- CLI: `list`, `show`, `install`, `remove`, `replace`, `bundle *`,
  `update`, `--dry-run`, `--yes`.
- Default catalog migrated from `obsolete/codium-setup`
  ([migration.md](migration.md)); old script deleted.

*Done when* `codium-setup bundle apply markdown cpp yocto git --yes`
reproduces what the old script did.

## M2 — TUI (done 2026-12-03)

- Installed / Catalog / Bundles views, filter, detail pane.
- Marking, plan dialog, apply with progress on worker thread.
- Snapshot tests of rendered views.

## M3 — Online information (done 2026-12-03)

- Open VSX client with cache, `--offline`.
- Outdated marker, `list --outdated`, descriptions for unknown extensions.
- Search Open VSX and install from the TUI.

## M4 — Catalog tooling (done 2026-12-03)

- `catalog export` (installed extensions → TOML snippet).
- JSON Schema for editor support (`catalog/catalog.schema.json`, kept up
  to date by a test; `catalog schema` prints it).

## M5 — Setup hints (done 2026-12-04)

- Catalog field `settings` (recommended `settings.json` entries), shown as
  a snippet in `show` and the TUI detail pane.
- `system-packages` command: install commands for the native packages of
  the installed extensions
  ([ADR 0009](decisions/0009-settings-and-system-packages-as-hints.md)).

## Later / ideas

- Editing the catalog from the TUI (explicitly not wanted for now).
- Install VSCodium itself (repo setup per distro).
- Write the recommended `settings` into `settings.json` (JSONC with
  comments; needs a comment-preserving editor). Not wanted for now.
- Check presence of `system_packages` (`rpm -q` / `dpkg -s`).
