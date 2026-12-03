# 0001 — Implementation language: Rust

- Status: Accepted
- Date: 2026-12-03

## Context
The Bash script is hard to extend (state, interactive UI, structured
data). We want a single binary with a good TUI ecosystem.

## Options
- **Rust** — single binary, strong typing for the catalog model, mature
  TUI (`ratatui`) and CLI (`clap`) crates; toolchain already installed
  (cargo 1.99). Slower to write than a script.
- **Go** (bubbletea) — equally good TUI story, single binary; not the
  user's preference.
- **Python** (textual) — fastest to write; needs a runtime/venv, weaker
  for distribution.

## Decision
Rust, stable toolchain, edition 2024 (user preference, fits the goals).

## Consequences
Single binary installable via `cargo install --path .` into
`~/.cargo/bin` (or copied to `~/.local/bin`).
