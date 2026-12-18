# 0010 — Webview search patch lives in this repository, outside the tool

- Status: Accepted
- Date: 2026-12-18

## Context

Search in webviews (Markdown previews and others) is broken in VSCodium,
because its Electron lacks `findInFrame`. A patch for the VSCodium
installation fixes this
([patches/webview-find](../../patches/webview-find/README.md)). It serves
the same purpose as this project, a usable VSCodium setup, but was kept in
an unversioned directory.

## Options

- A — Own directory on `main`: visible and linked with the docs; adds
  JavaScript and Bash to a Rust repository.
- B — Orphan branch: isolated, but hard to discover and cannot be changed
  together with the docs.
- C — Part of `codium-setup`: convenient, but the tool would modify the
  VSCodium installation (root needed for the RPM, unsuitable for Flatpak),
  and fixing the patch for a new VSCodium version would need a new release.

## Decision

A: `patches/webview-find/`. The tool neither contains nor calls it.

## Consequences

- ADR 0009 stays valid: the tool never needs root and never touches files
  outside the extensions directory and its cache.
- The patch has to be applied again by hand after each VSCodium update.
- `cargo test` does not cover it; it has its own test.
- A read-only check in the tool for a missing patch, or an apply/revert
  command, would need a new ADR.
