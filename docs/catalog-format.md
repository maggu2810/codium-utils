# Catalog format

Status: **agreed** (2026-12-03). Format choice:
[ADR 0003](decisions/0003-catalog-format-toml.md); which file is used:
[ADR 0007](decisions/0007-config-and-catalog-resolution.md).

## File

- The catalog is **one TOML file**. The default catalog lives in this repo
  at `catalog/catalog.toml` and is embedded into the binary at build time.
- A user catalog (`$XDG_CONFIG_HOME/codium-setup/catalog.toml`, `catalog`
  in `config.toml`, or `--catalog <path>`) **replaces** the default one
  completely; there is no merging. `codium-setup catalog default` prints
  the embedded catalog as a starting point for an own copy.
- Keys use `snake_case`.
- The TOML file is only the on-disk format: it is parsed into raw
  structures, validated, and converted into the internal domain model
  (see [architecture.md](architecture.md)). Switching to another format
  later only requires a new reader.

## Categories

```toml
[categories.markdown]
name = "Markdown & documentation"

[categories.cpp]
name = "C / C++"
```

Categories are only for grouping and filtering in the UI.

## Extensions

Keyed by the extension id (`publisher.name`, lower-case). Keying by id lets
TOML itself reject duplicates and makes entries easy to find with `grep`.

```toml
[extensions."llvm-vs-code-extensions.vscode-clangd"]
name        = "clangd"
category    = "cpp"
description = "C/C++ language server based on clangd."
why = """
Primary C/C++ language server: completion, diagnostics, navigation,
clang-tidy, formatting. Works for native and cross-compiled Yocto code.
"""
notes       = "Needs compile_commands.json (CMAKE_EXPORT_COMPILE_COMMANDS=ON)."
tags        = ["lsp"]

[extensions."llvm-vs-code-extensions.vscode-clangd".system_packages]
linux.fedora   = ["clang-tools-extra"]
linux.debian   = ["clangd"]
macos.brew     = ["llvm"]
windows.winget = ["LLVM.LLVM"]

[extensions."kylinideteam.kylin-clangd"]
name        = "Kylin clangd"
category    = "cpp"
status      = "deprecated"
replaced_by = ["llvm-vs-code-extensions.vscode-clangd"]
why         = "Replaced by the official LLVM clangd extension."
```

### Fields

| Field | Type | Req. | Meaning |
|---|---|---|---|
| `name` | string | no | Display name; falls back to Open VSX data or the id. |
| `category` | string | yes | Key of `[categories]`. |
| `description` | string | no | What the extension does. |
| `why` | string | no | Why we use it / why it is deprecated. |
| `notes` | string | no | Free-form hints (setup, configuration). |
| `warning` | string | no | Important caveat (privacy, licence, side effects). Shown highlighted in `show`, the TUI detail pane and bundle member lists (`⚠`), and repeated as `WARNING` in the plan before the extension is installed. |
| `status` | enum | no | `active` (default) or `deprecated`. |
| `replaced_by` | array of ids | no | Successors; only allowed with `deprecated`, and each successor must be `active`. Empty + `deprecated` = "just remove". |
| `conflicts_with` | array of ids | no | Should not be installed together (shown as warning). |
| `system_packages` | table, see below | no | Native packages the extension needs. |
| `settings` | table, see below | no | Recommended `settings.json` entries. |
| `pre_release` | bool | no | Install the pre-release channel. |
| `version` | string | no | Pin to this version (rare; default: latest). |
| `tags` | array of strings | no | Free tags for search/filter. |

Whether an extension is mandatory or optional is **not** a property of the
extension but of a bundle (see below).

### `system_packages`

Two levels: operating system, then the package source on that OS. Only
known entries are written; a missing entry means "unknown", not "none".

| OS key | Second level | Matched against |
|---|---|---|
| `linux` | distribution id: `fedora`, `rhel`, `debian`, `ubuntu`, `arch`, `opensuse-tumbleweed`, … | `ID` from `/etc/os-release`, then each entry of `ID_LIKE` as fallback |
| `macos` | package manager: `brew`, `port` | — (all listed are shown) |
| `windows` | package manager: `winget`, `choco`, `scoop` | — (all listed are shown) |

The value is either a list of native packages, or a table with the native
packages under `native` plus packages of user-level installers that run
without `sudo` — for tools a distribution does not package:

```toml
[extensions."mads-hartmann.bash-ide-vscode".system_packages]
linux.fedora = { native = ["ShellCheck", "golang"], go = ["mvdan.cc/sh/v3/cmd/shfmt@latest"] }
linux.debian = ["shellcheck", "shfmt"]
```

| Installer | Command (no `sudo`) |
|---|---|
| `go` | `go install <pkg>` (one line per package) |
| `cargo` | `cargo install <pkgs>` |
| `pipx` | `pipx install <pkgs>` |

Native commands are printed first, so they can provide the installer
itself (`golang` above). An unknown installer key is an error.

Rationale: on Linux the package *name* depends on the distribution, and
`ID_LIKE` gives a natural fallback (Ubuntu → `debian`, Rocky → `rhel`,
`fedora`), so an `ubuntu` entry is only needed where it differs from
`debian`. On macOS and Windows the name depends on the package manager,
not on the OS version.

The tool never installs them; it shows the packages for the current
system in the detail pane, after installing a bundle, and as ready-to-run
commands with `codium-setup system-packages`
([ADR 0009](decisions/0009-settings-and-system-packages-as-hints.md)).
Checking whether they are installed (`rpm -q`, `dpkg -s`, …) is a later
idea ([roadmap.md](roadmap.md)).

### `settings`

Recommended entries for the user `settings.json`, keyed by the setting
name; values are any TOML value and are converted to JSON.

```toml
[extensions."timonwong.shellcheck"]
category = "shell"
settings = { "bashIde.shellcheckPath" = "" }
```

`show` and the TUI detail pane print them as lines to paste into
`settings.json` (Ctrl+Shift+P → "Preferences: Open User Settings (JSON)"):

```json
"bashIde.shellcheckPath": "",
```

The tool does not write `settings.json` (see ADR 0009).

## Bundles

A bundle has **mandatory** and **optional** extensions. The same extension
may be mandatory in one bundle and optional in another.

```toml
[bundles.markdown]
name        = "Markdown & documentation"
description = "Preview, lint, spell-check, PlantUML."
extensions  = [
  "shd101wyy.markdown-preview-enhanced",
  "jebbs.plantuml",
  "davidanson.vscode-markdownlint",
  "streetsidesoftware.code-spell-checker",
  "yzhang.markdown-all-in-one",
]

[bundles.cpp]
name        = "C / C++"
includes    = ["cmake"]
extensions  = [
  "llvm-vs-code-extensions.vscode-clangd",
  "jeff-hykin.better-cpp-syntax",
]
optional    = [
  "vadimcn.vscode-lldb",
  "cschlosser.doxdocgen",
]
removes     = [
  "kylinideteam.kylin-cpp-pack",
  "franneck94.vscode-c-cpp-dev-extension-pack",
]
```

| Field | Type | Req. | Meaning |
|---|---|---|---|
| `name` | string | yes | Display name. |
| `description` | string | no | Shown in the bundle list. |
| `extensions` | array of ids | no | Mandatory: installed when the bundle is applied. |
| `optional` | array of ids | no | Offered unchecked in the TUI; installed with CLI `--with-optional` or `--with <id>[,<id>…]`. |
| `includes` | array of bundle keys | no | Bundles applied together with this one (transitively). |
| `removes` | array of ids | no | Uninstalled when the bundle is applied. |

Resolution when bundles are combined (via `includes` or by applying
several bundles at once): an extension that is mandatory in **any**
involved bundle is mandatory; otherwise it is optional if any bundle lists
it as optional.

Applying a bundle additionally replaces any *installed deprecated*
extension whose `replaced_by` intersects the extensions being installed.

## Validation rules (`codium-setup catalog check`)

Run automatically whenever the catalog is loaded; errors abort, warnings
are shown with `-v` and by `catalog check`.

Errors:

- Every id referenced in `replaced_by`, `conflicts_with`, bundle
  `extensions` / `optional` / `removes` has its own `[extensions]` entry.
- Every `category` and `includes` key exists.
- No cycles in `includes`.
- `replaced_by` only on `deprecated` entries; every successor is `active`
  (so replacement chains and cycles cannot occur).
- An id must not appear in both `extensions` and `optional` of the *same*
  bundle, nor in `removes` and `extensions`/`optional` of the same bundle.
- A bundle must not install (`extensions`/`optional`) a `deprecated`
  extension.
- Ids are lower-case `publisher.name`.
- Unknown user-level installer in `system_packages` (known: `native`,
  `go`, `cargo`, `pipx`).

Warnings:

- Unknown OS key in `system_packages`.
- `active` extension that belongs to no bundle (fine, but worth seeing).

## Editor support

A JSON Schema generated from the raw Rust types (`schemars`) is kept in
the repo (`catalog/catalog.schema.json`), so editors with Taplo /
Even Better TOML validate and complete the file via
`#:schema ./catalog.schema.json` at its top.
