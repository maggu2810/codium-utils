# Catalog review

Periodic review of the extensions in [`catalog/catalog.toml`](../catalog/catalog.toml):
are they still available, maintained, and the best choice?
Run `codium-setup catalog check --verify` first; it checks every id on
Open VSX.

## Review 2026-12-03

Sources: Open VSX API (latest release, deprecation flag, downloads), GitHub
repository activity (`gh api repos/...`), upstream issues and READMEs.

### Applied

| Extension | Finding | Change |
|---|---|---|
| `webfreak.code-debug` | Wrong id; not on Open VSX. Native Debug is `webfreak.debug`. | id corrected |
| `yoctoproject.yocto-bitbake` | Wrong id; not on Open VSX. Official id is `yocto-project.yocto-bitbake` (2.10.0, 2026-08). | id corrected |
| `twxs.cmake` | Last release 2020. CMake Tools ≥ 1.20 includes CMake language support; maintainers: "TWXS is no longer needed" ([vscode-cmake-tools#4288](https://github.com/microsoft/vscode-cmake-tools/issues/4288)). | `deprecated`, `replaced_by = ms-vscode.cmake-tools`; removed from bundle `cmake` |
| `timonwong.shellcheck` | Bundles ShellCheck binaries for common platforms. | `system_packages` removed, note added |

### Proposals (need a decision)

| # | Extension | Finding | Proposal |
|---|---|---|---|
| P1 | `webfreak.debug` (Native Debug) | Last Open VSX release 0.27.0 (2024-02); repository activity until 2025-08. | Use `eclipse-cdt.cdt-gdb-vscode` (Eclipse CDT GDB Debug Adapter, 3.0.0 2026-11, ~1 M downloads) for GDB: `gdb` (local) and `gdbtarget` (remote gdbserver, attach/launch) — fits Yocto/embedded. Make it mandatory in `yocto`, optional in `cpp`; deprecate Native Debug with `replaced_by` CDT GDB. |
| P2 | `bbenoist.doxygen` | Unmaintained since 2017; only provides a language for `.dox` files, **not** Doxygen highlighting in C/C++ comments (the old script's description was wrong). | Deprecate without replacement, unless `.dox` files are used. |
| P3 | `jeff-hykin.better-cpp-syntax` | VSCodium's built-in C/C++ grammar *is* this grammar (VS Code `extensions/cpp/cgmanifest.json`); the extension only adds a possibly newer copy (Open VSX 1.27.1, 2024-07); clangd adds semantic highlighting on top. | Deprecate without replacement, or make optional in `cpp`. |
| P4 | `cheshirekow.cmake-format` | cmakelang: last release 0.6.13 (2021), repository inactive since 2024-05, not packaged in Fedora 45. Maintained alternative: `gersemi` (active 2026-10), but its VS Code extensions on Open VSX are new and small (< 1000 downloads, single maintainers). | Keep for now but make optional in `cmake`; revisit gersemi integration later. |
| P5 | `llvm-vs-code-extensions.lldb-dap` | Official LLDB DAP extension by LLVM (active, needs the `lldb` package; Fedora: `lldb`). | Add as optional in `cpp`, as alternative to CodeLLDB. |
| P6 | `kweihmann.oelint-vscode` | Linter integration for BitBake recipes (`oelint-adv`), small user base. | Add as optional in `yocto`. |
| P7 | More Kylin extensions on Open VSX (`kylinideteam.cmake-intellisence`, `kylinideteam.kylin-debug`) | Same overlap as the other Kylin entries. | Add as `deprecated` (replaced by CMake Tools / the chosen GDB debugger) so `replace` cleans them up. |

### Kept as is

`shd101wyy.markdown-preview-enhanced`, `davidanson.vscode-markdownlint`,
`streetsidesoftware.code-spell-checker`, `llvm-vs-code-extensions.vscode-clangd`,
`ms-vscode.cmake-tools`, `vadimcn.vscode-lldb`, `eamodio.gitlens`,
`yocto-project.yocto-bitbake`, `timonwong.shellcheck`: actively released in 2026.

`yzhang.markdown-all-in-one` (Open VSX 3.6.2 from 2024-01, repository active
2026-06), `jebbs.plantuml` (Open VSX 2.18.1 from 2024-04, repository active
2025-11), `cschlosser.doxdocgen` (1.4.0 from 2022, repository active 2026-02),
`13xforever.language-x86-64-assembly` (2025-05): slow release cadence but no
better maintained alternative on Open VSX.

GitLens: maintained, but some features require a GitKraken account/licence;
the free alternatives on Open VSX (`mhutchie.git-graph`, last release 2021)
are unmaintained.
