# User interface

Status: **agreed** (2026-12-03). Binary name: `codium-setup`.

## TUI

Started when the binary is run without a subcommand (or with `tui`).

### Layout (80×24 minimum)

```
┌ codium-setup ── [1]Installed  [2]Catalog  [3]Bundles ───── 3 pending ┐
│ Filter: clang_                                     Category: all      │
├───────────────────────────────────────────┬──────────────────────────┤
│ St Id                          Version    │ clangd                   │
│ ✓  llvm-vs-code-ext…vscode-clangd 0.6.0   │ llvm-vs-code-extensions. │
│ ⚠  kylinideteam.kylin-clangd   1.2.0  →R  │ vscode-clangd            │
│ ?  some.unknown-ext            0.1.0      │                          │
│ +  ms-vscode.cmake-tools       (install)  │ Category: C / C++        │
│ -  franneck94.c-cpp-runner     (remove)   │ Why: Primary C/C++ LSP … │
│                                           │ Fedora: clang-tools-extra│
│                                           │ Bundles: cpp             │
├───────────────────────────────────────────┴──────────────────────────┤
│ i install  d remove  r replace  u update  a apply  / filter  ? help  │
└──────────────────────────────────────────────────────────────────────┘
```

Status markers (also distinguishable without colour):

| Marker | Meaning |
|---|---|
| `✓` | installed, known |
| `?` | installed, not in catalog |
| `⚠` | installed, deprecated (`→R` = replacement available) |
| ` ` | not installed (catalog view) |
| `+` / `-` / `↻` | pending install / remove / update |
| `↑` | newer version on Open VSX (if network enabled) |

### Views

1. **Installed** — all installed extensions with status; default view.
   A banner shows "N deprecated extensions installed — press `R` to
   replace all".
2. **Catalog** — all catalog extensions grouped by category, installed or
   not; filter by category, status, tag.
3. **Bundles** — list of bundles; the right pane shows mandatory members
   (checked, fixed) and optional members (unchecked, toggleable) with their
   install state, plus the extensions the bundle removes. `Enter` toggles members,
   `a` queues the bundle.

The detail pane (right) always shows the selected item.

### Interaction model

Changes are **marked**, not executed immediately (like `aptitude`/`mc`):

| Key | Action |
|---|---|
| `↑`/`↓`, `j`/`k`, `PgUp`/`PgDn`, `g`/`G` | navigate |
| `Tab`, `1`–`3` | switch view |
| `/` | incremental filter on id/name/tags |
| `c` | cycle category filter |
| `i` | mark install |
| `d` | mark remove |
| `r` | mark replace (deprecated → successors) |
| `R` | mark replace for all deprecated installed |
| `u` / `U` | mark update / update all |
| `Space` | toggle mark |
| `p` | show pending plan |
| `a` | apply: show plan → confirm → execute with progress |
| `x` | clear all marks |
| `o` | open marketplace page in browser |
| `?` | help |
| `q` | quit (asks if marks are pending) |

## CLI

Every interactive capability has a non-interactive counterpart.
All mutating commands support `--dry-run` and `--yes`.

```
codium-setup                         # start TUI
codium-setup list [--unknown|--deprecated|--outdated] [--json]
codium-setup show <id>
codium-setup install <id>...         # catalog or arbitrary ids
codium-setup remove <id>...
codium-setup replace [<id>...]       # default: all deprecated installed
codium-setup bundle list
codium-setup bundle show <bundle>
codium-setup bundle apply <bundle>... [--with-optional | --with <id>...]
codium-setup update [<id>...]        # default: all
codium-setup catalog check           # validate catalog
codium-setup catalog path            # which catalog is in effect, and why
codium-setup catalog default         # print the embedded default catalog
codium-setup catalog export          # installed → TOML snippet
codium-setup config show             # effective configuration and sources
```

Global options: `--config <path>`, `--no-config`, `--catalog <path>`,
`--codium <cmd>`, `--extensions-dir <dir>`, `--offline` / `--online`,
`-v/--verbose`, `--color <when>`. All except `--config`, `--no-config`
and `-v` can also be set in `config.toml`; the command line wins
([ADR 0007](decisions/0007-config-and-catalog-resolution.md)).

Exit codes: `0` success, `1` error, `2` usage error, `3` partial failure
while applying a plan.
