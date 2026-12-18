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
| `+` / `-` / `⇄` / `↻` | pending install / remove / replace / update |
| `↑` | newer version on Open VSX (version column shows `old→new`) |

Only versions that run on the installed VSCodium count as updates. If a
newer stable version needs a newer VSCodium, the details (and `show`) list
it as "Incompatible: 0.3.3154 (needs VSCodium ^1.144.0)".

Every extension list (Installed, Catalog, bundle members, search results)
renders its rows with the same code, so markers, warning and deprecation
hints and the version column look identical everywhere. A fully installed
bundle shows `↑` when any of its members can be updated.

### Views

1. **Installed** — all installed extensions with status; default view.
   A banner shows "N deprecated extensions installed — press `R` to
   replace all".
2. **Catalog** — all catalog extensions sorted by category (catalog order),
   installed or not; filter by text and category.
3. **Bundles** — list of bundles with installed/mandatory counts, the
   resolved members of the selected bundle (including included bundles;
   mandatory ones checked and fixed, optional ones toggleable with
   `Space`), the extensions the bundle removes, and the details of the
   selected member.

### Column navigation

Each view is a row of columns (Miller columns); two adjacent columns are
visible, the focused one has a bold border and a `▸` in its title:

| View | Columns |
|---|---|
| Installed, Catalog | List → Details |
| Bundles | Bundles → Members → Details |

`→`/`l` and `←`/`h` step through the positions; with three columns:

| Position | Left pane | Right pane |
|---|---|---|
| 1 | **Bundles** (focus) | Members |
| 2 | Bundles | **Members** (focus) |
| 3 | **Members** (focus) | Details (follows the member cursor) |
| 4 | Members | **Details** (focus, `↑↓`/`PgUp`/`PgDn` scroll) |

`Esc` also steps back. Marking keys (`i`, `d`, `r`, `u`, `o`) always act on
the extension shown in the details, whichever pane has the focus. The
position is remembered per view.

### Interaction model

Changes are **marked**, not executed immediately (like `aptitude`/`mc`):

| Key | Action |
|---|---|
| `↑`/`↓`, `j`/`k`, `PgUp`/`PgDn`, `g`/`G` | navigate |
| `Tab`, `1`–`3` | switch view |
| `/` | incremental filter on id/name/tags (`Enter` keeps, `Esc` clears) |
| `c` | cycle category filter |
| `i` | mark install |
| `d` | mark remove |
| `r` | mark replace (deprecated → successors) |
| `R` | mark replace for all deprecated installed |
| `u` / `U` | mark update / update all |
| `Space` | unmark, or mark install (not installed) / replace (deprecated) |
| `a` or `p` | show plan → `Enter`/`y` applies with progress, `Esc` back |
| `x` | clear all marks |
| `o` | open marketplace page in browser |
| `s` | search Open VSX; in the results `i`/`Space` marks install, `/` new query, `Esc` closes |
| `?` | help |
| `q` / `Esc` | quit (asks if marks are pending); `Ctrl-C` quits at once |

Marks are validated immediately (e.g. installing an installed extension is
refused with a status message); conflicts between marks are reported when
the plan is built. The plan is applied on a worker thread; afterwards the
installed extensions are re-read and all marks are cleared.

## CLI

Every interactive capability has a non-interactive counterpart.
All mutating commands support `--dry-run` and `--yes`.

```
codium-setup                         # start TUI
codium-setup list [--unknown|--deprecated|--available|--outdated]
                  [--category <key>] [--bundle <key>] [--json]
codium-setup search <term>... [--limit N]   # Open VSX
codium-setup show <id>
codium-setup install <id>...         # catalog or arbitrary ids
codium-setup remove <id>...
codium-setup replace [<id>...]       # default: all deprecated installed
codium-setup bundle list
codium-setup bundle show <bundle>
codium-setup bundle apply <bundle>... [--with-optional | --with <id>...]
codium-setup update [<id>...]        # default: all
codium-setup system-packages [<id>...] # install commands for native packages
                                     # (default: installed extensions)
codium-setup catalog check [--verify] # validate catalog (--verify: ids exist on Open VSX)
codium-setup catalog path            # which catalog is in effect, and why
codium-setup catalog default         # print the embedded default catalog
codium-setup catalog export          # installed → TOML snippet
codium-setup config show             # effective configuration and sources
```

`system-packages` writes only the install commands to stdout (one line per
package source, e.g. `sudo dnf install …`); hints go to stderr. Run them
with `eval "$(codium-setup system-packages)"` or
`codium-setup system-packages | sh`.

Global options: `--config <path>`, `--no-config`, `--catalog <path>`,
`--codium <cmd>`, `--extensions-dir <dir>`, `--offline` / `--online`,
`-v/--verbose`, `--color <when>`. All except `--config`, `--no-config`
and `-v` can also be set in `config.toml`; the command line wins
([ADR 0007](decisions/0007-config-and-catalog-resolution.md)).

Exit codes: `0` success, `1` error, `2` usage error, `3` partial failure
while applying a plan.
