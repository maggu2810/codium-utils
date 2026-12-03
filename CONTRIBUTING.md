# Contributing

- Read [AGENTS.md](AGENTS.md) and the documents linked there.
- Run `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`
  before submitting.
- Catalog changes: run `codium-setup catalog check --verify` (the offline
  part is also covered by `cargo test`); schema changes need `UPDATE_SCHEMA=1 cargo test` and an
  update of [docs/catalog-format.md](docs/catalog-format.md).
- Every commit must be signed off (`git commit -s`), certifying the
  [Developer Certificate of Origin](https://developercertificate.org/).

## License of contributions

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed under the MIT license and the Apache
License, Version 2.0, without any additional terms or conditions.
