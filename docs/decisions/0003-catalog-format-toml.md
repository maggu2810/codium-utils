# 0003 — Catalog format: TOML

- Status: Accepted
- Date: 2026-12-03

## Context
The catalog is edited by hand, reviewed in diffs, and needs comments and
multi-line text (`why`, `notes`).

## Options
- **TOML** — comments, multi-line strings, first-class in Rust (`toml`,
  `toml_edit` for comment-preserving edits); tables keyed by id make
  duplicates a parse error. Deeply nested data is verbose (not needed
  here).
- **YAML** — compact, comments; the common Rust crate `serde_yaml` is
  unmaintained, alternatives are less established; indentation pitfalls;
  no good comment-preserving editor library.
- **JSON** — no comments, noisy for hand editing.

## Decision
TOML, a single file (see [catalog-format.md](../catalog-format.md)).
The file is read into raw serde structs and converted into a
format-independent domain model, so the format can be replaced later by
writing a new reader. A JSON Schema is generated for editor validation.

## Consequences
No comment-preserving writer is needed, since the application does not
edit the catalog.
