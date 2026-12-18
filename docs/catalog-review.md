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

### Decided and applied (follow-up, same day)

| # | Decision | Catalog change |
|---|---|---|
| P1 | GDB: use CDT GDB Debug Adapter | `eclipse-cdt.cdt-gdb-vscode` added (mandatory in `yocto`, optional in `cpp`); `webfreak.debug` deprecated → CDT GDB; `kylinideteam.cppdebug` now points to CDT GDB |
| P2 | Deprecate `bbenoist.doxygen` | deprecated without replacement (only `.dox` files, unmaintained since 2017); removed by bundle `cpp` |
| P3 | Deprecate `jeff-hykin.better-cpp-syntax` | deprecated without replacement (VSCodium's built-in C/C++ grammar comes from it); removed by bundle `cpp` |
| P4 | Replace cmake-format by gersemi | `cheshirekow.cmake-format` deprecated → `joyofmadness.vscode-gersemi-format` (mandatory in `cmake`). Chosen over `alexandar-djordjevic.gersemi-cmake-formatter`, which runs gersemi on the file on disk instead of the editor buffer. Needs `pipx install gersemi`. |
| P5 | Add LLDB DAP | `llvm-vs-code-extensions.lldb-dap` optional in `cpp` (Fedora: `lldb`) |
| P6 | Add oelint | `kweihmann.oelint-vscode` optional in `yocto` (needs `pipx install oelint-adv`) |
| P7 | Clean up more Kylin extensions | `kylinideteam.cmake-intellisence` (→ CMake Tools) and `kylinideteam.kylin-debug` (→ CDT GDB) added as deprecated and to the bundles' `removes` |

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

### Markdown (Mermaid, PlantUML, editing)

| Need | Current choice | Alternatives checked | Verdict |
|---|---|---|---|
| Preview with Mermaid + PlantUML + math, export | `shd101wyy.markdown-preview-enhanced` (0.8.41, 2026-11, 2.6 M downloads) | `bierner.markdown-mermaid` (Mermaid in the built-in preview only), `yss-tazawa.plantuml-markdown-preview` (new, 4 stars) | Keep MPE: the only one covering Mermaid **and** PlantUML; PlantUML renders locally (bundled jar + Java), no external server by default. |
| Standalone `.puml` files | `jebbs.plantuml` | — | Keep (no maintained alternative on Open VSX; the fork "PlantUML Next" is not on Open VSX). |
| Editing helpers (TOC, lists, shortcuts) | `yzhang.markdown-all-in-one` | — | Keep (de-facto standard; slow releases). |
| Lint / spelling | `davidanson.vscode-markdownlint`, `streetsidesoftware.code-spell-checker` | — | Keep (both actively released). |
| Mermaid syntax highlighting inside ```` ```mermaid ```` blocks | none | `bpruitt-goddard.mermaid-markdown-syntax-highlighting` (MIT, active 2026-09, 296 k) | **Proposal M1**: add, mandatory in `markdown`. |
| Standalone `.mmd` files | none | `mermaidchart.vscode-mermaid-chart` (official Mermaid extension, MIT, active, 2.2 M; includes optional Mermaid Chart cloud/AI features) | **Proposal M2**: add as optional. |
| WYSIWYG / Typora-like editor | none | `zaaack.markdown-editor` and `cweijan.vscode-office` (both Vditor-based, MIT, active; Mermaid, KaTeX, Graphviz), `jonathan-yeung.mark-sharp` (proprietary licence, paid features, telemetry), `markdown-inline-preview.markdown-inline-preview` (very new, 1 star) | **Proposal M3**: add `zaaack.markdown-editor` as optional. Caveat: Vditor renders PlantUML via the public `plantuml.com` server (diagram source leaves the machine). Office Viewer replaces the default editor for Markdown *and* Office/PDF files — more intrusive. |
| Grammar (beyond spelling) | none | `elijah-potter.harper` (Harper by Automattic, Apache-2.0, offline, Rust, active), `ltex-plus.vscode-ltex-plus` (LanguageTool, Java) | **Proposal M4**: add Harper as optional. |

#### Decisions (2026-12-03)

| # | Decision | Catalog change |
|---|---|---|
| M1 | Add | `bpruitt-goddard.mermaid-markdown-syntax-highlighting` mandatory in `markdown` |
| M2 | Standalone `.puml` / `.mmd` support at least optional | `jebbs.plantuml` stays mandatory; `mermaidchart.vscode-mermaid-chart` optional in `markdown` |
| M3 | Offer, with a clearly visible PlantUML caveat | `zaaack.markdown-editor` optional in `markdown` with the new catalog field `warning` (shown highlighted in `show`, TUI details, bundle member lists, and as `WARNING` in the plan) |
| M4 | Not added | Code Spell Checker already covers spelling; Harper would add grammar hints but duplicates spelling diagnostics. Can be added later as optional if wanted. |

### Shell (2026-12-04)

| Need | Current choice | Alternatives checked | Verdict |
|---|---|---|---|
| Linting | `timonwong.shellcheck` (0.48.5, 2026-12, bundles binaries) | Bash IDE's built-in ShellCheck integration (uses a system `shellcheck`, offers fix and "disable rule" quick fixes) | Keep for now; open question below. |
| Language support (completion, navigation, symbols, hover) | none | `mads-hartmann.bash-ide-vscode` (bash-lsp/bash-language-server, MIT, 1.43.2 from 2026-09, 215 k) | **Added**, mandatory in `shell` (user decision 2026-12-04). |
| Formatting (shfmt) | none | Bash IDE (uses `shfmt` on the PATH), `foxundermoon.shell-format` (downloads shfmt at runtime), `mkhl.shfmt` | Use Bash IDE; no separate formatter extension. `shfmt` listed as system package (Fedora has none). |

Caveat: with both extensions and a system `shellcheck`, every finding is
reported twice (`"bashIde.shellcheckPath": ""` avoids it).

### Rust (2026-12-04)

New category and bundle `rust` (user decision 2026-12-04: added as
proposed).

| # | Extension | Membership | Findings |
|---|---|---|---|
| R1 | `rust-lang.rust-analyzer` | mandatory | Official language server, MIT OR Apache-2.0, released daily; platform builds on Open VSX ship the server. Latest on Open VSX is a pre-release (0.4.x), stable is 0.3.x. Recommended `settings`: clippy on save, test explorer. System package `rustup`. |
| R2 | `vadimcn.vscode-lldb` | mandatory (stays optional in `cpp`) | Standard Rust debugger with Rust visualisers. |
| R3 | `tamasfe.even-better-toml` | mandatory | Extension release 2024-12, taplo repository active (2026-07); no better alternative. |
| R4 | `fill-labs.dependi` | optional, with `warning` | Freemium (paid "Dependi Pro"); successor of `serayuzgur.crates`. |
| R5 | `serayuzgur.crates` | deprecated → Dependi, removed by `rust` | Marked deprecated on Open VSX. |
| R6 | `usernamehw.errorlens` | optional | MIT, active, 1.5 M downloads; not Rust-specific. |

Not added: `swellaby.vscode-rust-test-adapter` (last release 2021,
replaced by rust-analyzer's test explorer); separate Rust syntax
extensions (rust-analyzer provides semantic highlighting).

### Git (2026-12-15)

| Extension | Membership | Findings |
|---|---|---|
| `github.vscode-pull-request-github` | optional in `git` (user request 2026-12-15) | Official GitHub extension, MIT, on Open VSX (0.174.0 from 2026-10). Optional because it only helps for GitHub-hosted repositories. |

### Markdown TOC (2026-12-18)

| Extension | Membership | Findings |
|---|---|---|
| `mackans95.markdown-toc-sidebar` | mandatory in `markdown` (user request 2026-12-18) | MIT, on Open VSX (0.5.0 from 2026-11, about 1200 downloads). Adds a TOC that follows scrolling to the built-in preview; VS Code's Outline view does not work there. Can be dropped if VS Code gets its own preview TOC ([PR #339113](https://github.com/microsoft/vscode/pull/339113)). |
