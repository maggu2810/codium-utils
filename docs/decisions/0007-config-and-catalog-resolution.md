# 0007 — Configuration file and catalog resolution

- Status: Accepted
- Date: 2026-12-03

## Context
The default catalog must work out of the box, but a user must be able to
use an own catalog. Most command-line options should also be settable
persistently.

## Decision

### Configuration file
`$XDG_CONFIG_HOME/codium-setup/config.toml` (fallback
`~/.config/codium-setup/config.toml`) is optional. It can set every
option that is a persistent preference rather than a per-call action:

```toml
catalog        = "~/dotfiles/codium/catalog.toml"
offline        = false
codium         = ["codium"]            # or ["flatpak", "run", "com.vscodium.codium"]
extensions_dir = "~/.vscode-oss/extensions"
color          = "auto"                # auto | always | never
gallery_url    = "https://open-vsx.org"
```

Precedence for every option: **command line > `config.toml` > built-in
default.** `--config <path>` selects another config file;
`--no-config` ignores it. Unknown keys are an error (typos must not be
silently ignored). `~` and `$VAR` are expanded in paths.

### Catalog resolution
The first match wins; the chosen catalog **replaces** the default (no
merging):

1. `--catalog <path>`
2. `catalog = …` in `config.toml`
3. `$XDG_CONFIG_HOME/codium-setup/catalog.toml`, if it exists
4. catalog embedded in the binary (`catalog/catalog.toml` of this repo)

`codium-setup catalog path` shows which one is in effect;
`codium-setup catalog default` prints the embedded one.

## Consequences
- No merge semantics to specify or test.
- A user copy of the catalog does not receive updates of the embedded
  default automatically; `catalog path` and a hint in the TUI header
  make it visible which catalog is used.
