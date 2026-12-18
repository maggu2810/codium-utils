# codium-setup

Manage [VSCodium](https://vscodium.com/) extensions with a curated catalog:
list what is installed, install / remove / update extensions, replace
deprecated extensions by their successors, and install **bundles** such as
*Markdown*, *C / C++*, *CMake*, *Rust*, *Shell* or *Yocto* in one step.

## Installation

```sh
cargo install --path .
```

This puts `codium-setup` into `~/.cargo/bin`. VSCodium's `codium` command
must be on the `PATH` (or configured, see below).

### Static binary (any Linux distribution)

A fully static binary, built against musl, runs on every Linux system of
the same architecture, independent of the distribution's glibc:

```sh
rustup target add x86_64-unknown-linux-musl     # once
cargo build --release --target x86_64-unknown-linux-musl
```

The result is `target/x86_64-unknown-linux-musl/release/codium-setup`.
HTTPS uses the system CA bundle at runtime, so the target system needs one
(e.g. the `ca-certificates` package).

## Usage

```sh
codium-setup                      # interactive terminal UI
codium-setup list                 # installed extensions and their catalog state
codium-setup list --available     # catalog extensions that are not installed
codium-setup list --outdated      # newer versions on Open VSX
codium-setup show <id>            # details, reasons, system packages, settings
codium-setup search <term>        # search Open VSX
codium-setup bundle list
codium-setup bundle show cpp
codium-setup bundle apply markdown cpp yocto git [--with-optional | --with <id>,...]
codium-setup install <id>...
codium-setup remove <id>...
codium-setup replace              # replace all installed deprecated extensions
codium-setup update [<id>...]     # default: update all
codium-setup system-packages [<id>...]  # install commands for native packages
codium-setup catalog check [--verify]   # --verify: every id exists on Open VSX
codium-setup catalog path|default|export|schema
codium-setup config show
```

The complete reference of commands, options and TUI key bindings is
[docs/user-interface.md](docs/user-interface.md); `codium-setup --help`
and `codium-setup <command> --help` show the same on the command line.

Commands that need Open VSX (`list --outdated`, `search`, version info in
`show` and the TUI) are disabled by `--offline`; responses are cached for
six hours in `$XDG_CACHE_HOME/codium-setup/`.

Every changing command first prints its plan. Use `-n/--dry-run` to stop
there and `-y/--yes` to skip the confirmation. Exit codes: `0` success,
`1` error, `2` usage error, `3` some actions failed.

## System packages and settings

Some extensions need native tools (clangd, ShellCheck, rustup, …). The
tool never installs them itself; it shows the needed packages for the
current distribution in `show`, in the TUI detail pane and after
`bundle apply`.

`codium-setup system-packages` prints the install commands for all
installed extensions (or the given ids). Only the commands go to stdout,
one per line: the native package manager first (`sudo dnf install …`),
then user-level installers without `sudo` (`go install …`). Run them
with:

```sh
codium-setup system-packages                # review first
eval "$(codium-setup system-packages)"      # run them in the current shell
codium-setup system-packages | sh           # or in a subshell
```

Already installed packages are skipped by the package managers, so the
commands can be run again at any time.

Recommended `settings.json` entries (e.g. clippy on save for
rust-analyzer) are shown as a snippet in `show` and the TUI detail pane.
Paste them via Ctrl+Shift+P → "Preferences: Open User Settings (JSON)";
the tool does not edit `settings.json`.

## Catalog

The catalog describes known extensions (category, reason, deprecation and
replacement, native packages, recommended settings) and bundles. The default catalog
[`catalog/catalog.toml`](catalog/catalog.toml) is built into the binary.
The format is documented in [docs/catalog-format.md](docs/catalog-format.md).

To use an own catalog, start from the default one:

```sh
mkdir -p ~/.config/codium-setup
codium-setup catalog default > ~/.config/codium-setup/catalog.toml
```

The first match wins: `--catalog <path>`, `catalog = "…"` in
`config.toml`, `$XDG_CONFIG_HOME/codium-setup/catalog.toml`, the built-in
catalog.

## Configuration

Optional file `$XDG_CONFIG_HOME/codium-setup/config.toml` (usually
`~/.config/codium-setup/config.toml`); command-line options take
precedence:

```toml
catalog        = "~/dotfiles/codium/catalog.toml"
offline        = false
codium         = ["flatpak", "run", "com.vscodium.codium"]   # or "codium"
extensions_dir = "~/.vscode-oss/extensions"
color          = "auto"                                     # auto | always | never
gallery_url    = "https://open-vsx.org"
```

`codium-setup config show` prints the effective values and their origin.

## Corporate proxy / TLS inspection (e.g. Zscaler)

VSCodium's Node/Electron stack may ignore the system CA store when
downloading extensions. Point it to the system bundle, e.g. on Fedora:

```sh
export NODE_EXTRA_CA_CERTS=/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem
```

`codium-setup` prints this hint when an installation fails with a
certificate error.

## Search in webviews (Markdown preview, …)

In VSCodium, `Ctrl+F` finds nothing in webviews such as the Markdown
preview. [patches/webview-find](patches/webview-find/README.md) contains a
patch for the VSCodium installation that fixes this; it is separate from
`codium-setup`. See also [docs/markdown.md](docs/markdown.md) for reading
and editing Markdown in VSCodium.

## Development

See [AGENTS.md](AGENTS.md) and [docs/](docs/). Before committing:
`cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`.
Contributions: [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
