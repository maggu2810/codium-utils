# Architecture

Status: **agreed** (2026-12-03).

## Overview

```
          +-------------------+        +--------------------+
          |   CLI (clap)      |        |   TUI (ratatui)    |
          +---------+---------+        +----------+---------+
                    |                             |
                    +-------------+---------------+
                                  |
                          +-------v--------+
                          |     core       |   pure logic, no I/O
                          | inventory,     |
                          | planner, model |
                          +---+--------+---+
                              |        |
                 +------------v--+  +--v-----------------+
                 | catalog       |  | backend            |
                 | (TOML load,   |  | trait ExtensionMgr |
                 |  validate,    |  |  - CodiumCli       |
                 |  edit)        |  |  - Fake (tests)    |
                 +---------------+  +--+-----------------+
                                       |
                              codium --list-extensions ...
                                       |
                 +---------------------v---+
                 | marketplace (optional)  |  Open VSX REST API
                 +-------------------------+
```

One package with a library target (`src/lib.rs`, all logic) and a thin
binary (`src/main.rs`); the library could become its own crate later.

## Modules

| Module | Responsibility |
|---|---|
| `catalog` | Two layers: `catalog::raw` (serde structs mirroring the file, `deny_unknown_fields`, JSON Schema) and the domain model `catalog::model` (`Catalog`, `Extension`, `Bundle`, bundle resolution). `catalog::build` converts raw → model and reports errors/warnings (F13). Only `catalog::raw` knows the file format, so another format needs only a new reader. |
| `backend` | Trait `ExtensionManager` with `list_installed()`, `install(id, version, force)`, `uninstall(id)`, `update_all()`. Implementation `CodiumCli` runs the configured executable; `FakeBackend` for tests. |
| `marketplace` | Optional Open VSX client: latest version, description, search ([ADR 0005](decisions/0005-open-vsx-metadata.md)). |
| `inventory` | Joins installed list + catalog into rows with a status (F2). |
| `plan` | Builds a `Plan` (ordered list of `Action`s) from user intents: install, remove, replace, apply bundle, update. Resolves bundle includes, removes duplicates and no-ops. |
| `apply` | Executes a plan step by step through the backend, emitting progress events (consumed by TUI and CLI). |
| `cli`, `commands` | `clap` definitions and the non-interactive subcommands ([user-interface.md](user-interface.md)). |
| `style` | Minimal ANSI colouring for CLI output (`--color`, `NO_COLOR`). |
| `tui` | `ratatui` + `crossterm` application: state, views, key handling. |
| `config` | Load `config.toml`, merge with CLI options (CLI wins), resolve the catalog source ([ADR 0007](decisions/0007-config-and-catalog-resolution.md)). |
| `platform` | Detect OS and `/etc/os-release` `ID`/`ID_LIKE` to select `system_packages`. |

## Plan / apply model

All modifications go through the same pipeline, in TUI and CLI:

1. **Intent** — e.g. "apply bundle `cpp`", "replace all deprecated",
   "uninstall X".
2. **Plan** — `core::plan` converts intents into concrete actions against
   the current inventory, e.g.

   ```
   uninstall  kylinideteam.kylin-clangd        (replaced by clangd)
   install    llvm-vs-code-extensions.vscode-clangd
   skip       ms-vscode.cmake-tools            (already installed)
   ```

3. **Confirm** — the plan is shown; nothing happens without confirmation
   (TUI dialog, CLI `--yes` or interactive prompt, `--dry-run` stops here).
4. **Apply** — actions run sequentially (the `codium` CLI is not safe to run
   in parallel against the same extensions dir). Uninstalls run before
   installs to avoid conflicts. Failures are collected; the run continues
   with independent actions and reports a summary at the end.
5. **Refresh** — the inventory is re-read.

In the TUI the apply step runs on a worker thread; the UI stays responsive
and shows per-action progress.

## External interfaces

### `codium` CLI ([ADR 0004](decisions/0004-backend-codium-cli.md))

| Purpose | Command |
|---|---|
| version | `codium --version` (compatibility check, see below) |
| list | `codium --list-extensions --show-versions` |
| install | `codium --install-extension <id>[@<version>] [--pre-release]` |
| update one | `codium --install-extension <id> --force` |
| update all | `codium --update-extensions` |
| uninstall | `codium --uninstall-extension <id>` |
| custom dir | `--extensions-dir <dir>` added to every call if configured |

Extension ids are compared case-insensitively (VSCodium does so).

`~/.vscode-oss/extensions/extensions.json` contains richer metadata
(install timestamp, source, pre-release flag). It may be read as an
optional, read-only source; the CLI remains authoritative.

### Open VSX (disabled by `--offline`)

`GET https://open-vsx.org/api/{namespace}/{name}` returns latest version,
display name, description, deprecation info. Used lazily and cached.

The latest version is not always what `codium` installs: it may be a
pre-release or need a newer VSCodium (`engines.vscode`). `codium` then
silently installs an older version and reports success. In these cases
`POST /vscode/gallery/extensionquery` lists all versions and the newest
stable one that runs on the installed VSCodium is used. The cache is
discarded when the VSCodium version changes.

## Configuration and files

Details and precedence: [ADR 0007](decisions/0007-config-and-catalog-resolution.md).

| Path | Purpose |
|---|---|
| `catalog/catalog.toml` (repo) | default catalog, embedded into the binary |
| `$XDG_CONFIG_HOME/codium-setup/config.toml` | optional tool configuration |
| `$XDG_CONFIG_HOME/codium-setup/catalog.toml` | optional user catalog, replaces the default |
| `--catalog <path>` / `catalog = …` in config | explicit catalog, highest precedence |
| `$XDG_CACHE_HOME/codium-setup/` | Open VSX cache |

## Intended dependencies

Pick the latest stable versions at implementation time.

| Crate | Use |
|---|---|
| `ratatui`, `crossterm` | TUI |
| `clap` (derive) | CLI |
| `serde`, `toml` | catalog and config |
| `schemars` | JSON Schema for the catalog |
| `anyhow`, `thiserror` | errors |
| `etcetera` (XDG strategy on all platforms) or `directories` | config/cache paths |
| `ureq` or `reqwest` (blocking, rustls + platform verifier) | Open VSX, must honour system CA store (N3) |
| `include_dir` (or `include_str!`) | embedded default catalog |
| `insta` (dev) | snapshot tests for plans and rendered TUI buffers |

## Testing strategy

- Catalog parsing/validation: unit tests with fixture files.
- Planner: pure functions, table-driven tests and snapshot tests of plans.
- Backend: `FakeBackend` for core tests; parsing of `codium` output tested
  with captured outputs; an ignored-by-default integration test that runs
  against a temporary `--extensions-dir`.
- TUI: render into `ratatui::backend::TestBackend` and snapshot the buffer.
