# Requirements

Status: **agreed** (2026-12-03).

## Goals

1. See at a glance which VSCodium extensions are installed and how each
   relates to the catalog (known / unknown, deprecated, part of a bundle).
2. Install, remove, and update extensions interactively from a TUI.
3. Replace a deprecated extension by its successor with a single action.
4. Install a bundle (e.g. *Markdown*, *C++*, *CMake*, *Yocto*) in one step,
   including removal of extensions the bundle declares as conflicting.
5. Keep the knowledge (categories, reasons, deprecations, bundles, system
   dependencies) in a plain-text catalog that is easy to read, edit, diff,
   and review.
6. Be scriptable: every TUI action also exists as a non-interactive CLI
   subcommand, so a fresh machine can be set up with one command.

## Non-goals (initially)

- Installing VSCodium itself (repository setup, `dnf install codium`).
  Documented in [migration.md](migration.md), may come later.
- Managing `settings.json`, keybindings, or profiles (recommended
  settings are only *shown* as a snippet).
- Installing operating-system packages (the tool only *shows* the
  `dnf`/`apt` packages an extension needs).
- Editing the catalog from within the application; it is edited by hand
  (or in an agent session).
- Supporting Microsoft VS Code (could be possible via configurable
  executable, but is not tested).
- Windows / macOS support (Linux first; nothing should block them on purpose).

## Functional requirements

### Inventory

- **F1** List installed extensions with id and version.
- **F2** Classify each installed extension:
  - *known* — present in the catalog,
  - *unknown* — not in the catalog,
  - *deprecated* — catalog says it should no longer be used,
  - *has replacement* — catalog names one or more successors.
- **F3** List catalog extensions that are not installed, filterable by
  category and bundle.
- **F4** Show details of an extension: description, reason ("why"),
  category, notes, required system packages, replacement, bundles it
  belongs to, marketplace link.
- **F5** (network, disabled by `--offline`) Show whether a newer
  version is available
  on Open VSX.

### Changes

- **F6** Install one or more extensions (catalog or arbitrary id).
- **F7** Uninstall one or more extensions.
- **F8** Replace: uninstall a deprecated extension and install its
  replacement(s); offered for all deprecated installed extensions at once.
- **F9** Install a bundle: install its mandatory members and the optional
  members selected by the user, remove its
  conflicting extensions; bundles may include other bundles.
- **F10** Update a single extension or all installed extensions.
- **F11** All changes are first collected as a **plan**, shown to the user
  (and in CLI `--dry-run`), then applied; the result of each step is
  reported. Operations are idempotent (installing an installed extension
  or removing a missing one is a no-op, not an error).

### Catalog

- **F12** Read the catalog from a TOML file
  ([ADR 0003](decisions/0003-catalog-format-toml.md)); a default catalog
  is embedded in the tool, a user catalog replaces it
  ([ADR 0007](decisions/0007-config-and-catalog-resolution.md)).
- **F13** Validate the catalog (`check` subcommand): unique ids, every
  referenced id/bundle exists, no replacement cycles, no bundle cycles.
- **F14** Show the native packages an extension needs for the current
  OS / distribution (`system_packages`), also after applying a bundle.
  `system-packages` prints the install commands for all installed
  extensions, ready for `eval` ([ADR 0009](decisions/0009-settings-and-system-packages-as-hints.md)).
- **F14a** Show recommended `settings.json` entries of an extension
  (`settings`) as a snippet to paste.
- **F15** Export the currently installed extensions as a list / bundle
  snippet (helps maintaining the catalog).

## Non-functional requirements

- **N1** Single static-ish binary, no runtime besides `codium`.
- **N2** Fast start: the inventory view appears without network access;
  network-dependent information is loaded lazily.
- **N3** Works behind a TLS-inspecting corporate proxy (Zscaler): HTTPS
  must use the system CA store; `HTTPS_PROXY` / `NO_PROXY` are honoured.
- **N4** Never modifies anything without an explicit confirmation (TUI)
  or an explicit subcommand (CLI).
- **N5** Usable in an 80×24 terminal; keyboard-only; readable without
  colours.
- **N6** The `codium` executable is configurable (e.g. `codium-insiders`,
  `flatpak run com.vscodium.codium`), as is the extensions directory.
- **N7** Persistent preferences (catalog path, offline, executable, …)
  can be set in `$XDG_CONFIG_HOME/codium-setup/config.toml`; command-line
  options take precedence
  ([ADR 0007](decisions/0007-config-and-catalog-resolution.md)).
