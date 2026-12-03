# 0005 — Optional online metadata from Open VSX

- Status: Accepted
- Date: 2026-12-03

## Context
VSCodium installs from Open VSX. Showing "update available", descriptions
of unknown extensions, and search requires online data.

## Options
- **Open VSX REST API** (`/api/{namespace}/{name}`, `/api/-/search`) —
  simple JSON, no auth.
- **No online features** — simpler, but no update indicator or search.

## Decision
Optional Open VSX client, loaded lazily in the background, cached in
`$XDG_CACHE_HOME`, disabled with `--offline` / config. The HTTP client uses
the system trust store (rustls with platform verifier or native-tls) and
honours proxy environment variables, so it works behind Zscaler.
The gallery URL is configurable (read from VSCodium's `product.json` if
possible).

## Consequences
Online by default; `--offline` (or `offline = true` in `config.toml`)
disables all network access. Scheduled for M3.
