# Migration from `obsolete/codium-setup`

The Bash script `obsolete/codium-setup` (moved
here from `~/.local/bin/`) is the source for the initial default catalog
`catalog/catalog.toml`. The migration is done (M1); the script has been
deleted and remains available in the git history.

## Corrections made during migration

- Two ids in the script were wrong and could never be installed from
  Open VSX: `webfreak.code-debug` is `webfreak.debug` (Native Debug), and
  `yoctoproject.yocto-bitbake` is `yocto-project.yocto-bitbake`. This is
  why these extensions were missing on the machine. Corrected on
  2026-12-03; `catalog check --online` now detects such errors.
- `twxs.cmake` is deprecated in favour of `ms-vscode.cmake-tools`, which
  includes CMake language support since 1.20.
- `timonwong.shellcheck` bundles ShellCheck binaries; the system package
  entry was removed.

- `java-17-openjdk-headless` and `cmake-format` no longer exist in the
  Fedora 45 repositories: PlantUML uses `java-25-openjdk-headless`;
  cmake-format has only a Debian package entry, with a `pipx install
  cmakelang` note.

## Extensions installed by the script

This is the state at migration time; later changes are recorded in
[catalog-review.md](catalog-review.md).

All of them stay `active`. Bundle membership: **M** = mandatory,
**O** = optional.

| Id | Category | Bundles | `system_packages` (known) |
|---|---|---|---|
| `shd101wyy.markdown-preview-enhanced` | markdown | markdown M | |
| `jebbs.plantuml` | markdown | markdown M | fedora: `java-17-openjdk-headless`, `graphviz` |
| `davidanson.vscode-markdownlint` | markdown | markdown M | |
| `streetsidesoftware.code-spell-checker` | markdown | markdown M | |
| `yzhang.markdown-all-in-one` | markdown | markdown M | |
| `bbenoist.doxygen` | docs | cpp M | |
| `cschlosser.doxdocgen` | docs | cpp O | |
| `llvm-vs-code-extensions.vscode-clangd` | cpp | cpp M | fedora: `clang-tools-extra` |
| `jeff-hykin.better-cpp-syntax` | cpp | cpp M | |
| `vadimcn.vscode-lldb` | debug | cpp O | |
| `webfreak.debug` (script: `webfreak.code-debug`) | debug | yocto M, cpp O | fedora: `gdb` |
| `ms-vscode.cmake-tools` | cmake | cmake M | fedora: `cmake` |
| `twxs.cmake` | cmake | — (deprecated → `ms-vscode.cmake-tools`) | |
| `cheshirekow.cmake-format` | cmake | cmake M | fedora: `cmake-format` |
| `13xforever.language-x86-64-assembly` | asm | asm M | |
| `yocto-project.yocto-bitbake` (script: `yoctoproject.yocto-bitbake`) | yocto | yocto M | |
| `timonwong.shellcheck` | shell | shell M (yocto includes shell) | — (bundled by the extension) |
| `eamodio.gitlens` | git | git M | |

Bundle includes: `cpp` → `cmake`, `yocto` → `shell`.

Only Fedora package names are known from the script. Names for other
distributions/OSes are added during migration where they can be verified
(see [catalog-format.md](catalog-format.md#system_packages)).

The "Why" comments of the script become the `why` fields; the setup hints
(e.g. `CMAKE_EXPORT_COMPILE_COMMANDS`, `EXTRA_IMAGE_FEATURES`) become
`notes`.

## Extensions removed by the script → `status = "deprecated"`

| Id | `replaced_by` | In `removes` of bundle |
|---|---|---|
| `kylinideteam.kylin-cpp-pack` | — (meta pack, just remove) | cpp |
| `kylinideteam.kylin-clangd` | `llvm-vs-code-extensions.vscode-clangd` | cpp |
| `kylinideteam.kylin-cmake-tools` | `ms-vscode.cmake-tools` | cmake |
| `kylinideteam.cppdebug` | `webfreak.debug` | cpp |
| `franneck94.vscode-c-cpp-dev-extension-pack` | — (meta pack) | cpp |
| `franneck94.c-cpp-runner` | `ms-vscode.cmake-tools` | cpp |
| `franneck94.vscode-c-cpp-config` | `llvm-vs-code-extensions.vscode-clangd` | cpp |

## Other content of the script

- **Corporate CA / Zscaler hint** (`NODE_EXTRA_CA_CERTS`): becomes a
  section in the future user README, and the tool warns when `codium`
  fails with a certificate error while the variable is unset.
- **Final "recommended Fedora packages" output**: replaced by showing the
  `system_packages` of the applied bundles after `bundle apply`.
- **VSCodium repository setup** (dead code after `exit`): out of scope for
  now, kept here for reference:

  ```
  sudo tee -a /etc/yum.repos.d/vscodium.repo << 'EOF'
  [gitlab.com_paulcarroty_vscodium_repo]
  name=gitlab.com_paulcarroty_vscodium_repo
  baseurl=https://paulcarroty.gitlab.io/vscodium-deb-rpm-repo/rpms/
  enabled=1
  gpgcheck=1
  repo_gpgcheck=1
  gpgkey=https://gitlab.com/paulcarroty/vscodium-deb-rpm-repo/raw/master/pub.gpg
  metadata_expire=1h
  EOF
  sudo dnf install codium
  ```

## State of this machine (2026-12-03)

`yocto-project.yocto-bitbake`, `webfreak.debug`, `timonwong.shellcheck`
and `eamodio.gitlens` are not installed — not intentionally. After M1,
`codium-setup bundle apply yocto git` installs them.
