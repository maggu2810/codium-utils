# 0009 — Settings and system packages are shown, not applied

- Status: Accepted
- Date: 2026-12-04

## Context

Some extensions need native packages (`system_packages`) or work best with
a few `settings.json` entries (e.g. Bash IDE together with the ShellCheck
extension reports findings twice unless `bashIde.shellcheckPath` is
empty). The question was how far the tool should go.

## Options

System packages:

- A — Hints only (current behaviour): show the install command.
- B — Additionally check presence (`rpm -q`, `dpkg -s`) and show only the
  missing ones.
- C — Run the install command (with `sudo`) after confirmation in the
  plan.

Settings:

- A — Notes only (free text).
- B — Structured catalog field `settings`, shown as a ready-to-paste JSON
  snippet.
- C — The tool writes the keys into `settings.json` after confirmation.
  `settings.json` is JSONC (comments, trailing commas), so this needs a
  comment-preserving editor and conflict handling.

## Decision

- System packages: **A**, plus a command `system-packages` that prints the
  install commands for all installed (or given) extensions to stdout, so
  the user can run them deliberately: `eval "$(codium-setup system-packages)"`.
- Settings: **B**, a `settings` table per extension.

## Consequences

- The tool never needs root and never touches files outside the
  extensions directory and its cache.
- Package managers treat already installed packages as no-ops, so a
  presence check is not needed to run the printed commands.
- Settings stay a manual step; B keeps the door open for C later, since
  the data is already structured.
