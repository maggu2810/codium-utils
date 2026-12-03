# 0008 — License

- Status: Accepted
- Date: 2026-12-03

## Context
The project is open source; candidates are BSD, MIT and Apache-2.0.

## Options

| | MIT | BSD-2/3-Clause | Apache-2.0 |
|---|---|---|---|
| Length / simplicity | very short | very short | long |
| Explicit **patent grant** from contributors | no | no | **yes** (§3) |
| **Patent retaliation** (licence ends for whoever sues over patents in the work) | no | no | **yes** (§3) |
| Explicit contribution terms (inbound = outbound) | no | no | yes (§5) |
| Trademark clause | no | BSD-3: no-endorsement clause | yes (§6) |
| GPLv2 compatible | yes | yes | **no** (GPLv3 only) |
| Rust ecosystem convention | `MIT OR Apache-2.0` dual licence | rare | (part of the dual licence) |

Patents: MIT and BSD say nothing about patents; at most an *implied*
licence can be argued, which is legally uncertain. Apache-2.0 is the
only one of the three that explicitly grants users a licence to any
contributor patents covering their contribution and protects the project
against patent suits by contributors. If patents matter, Apache-2.0 is the
better choice; for a small tool like this, the difference is mostly
theoretical.

## Proposal
`MIT OR Apache-2.0` (dual licence, user's choice), as used by Rust
itself and most crates: users who need the patent grant take Apache-2.0,
users who need GPLv2 compatibility or brevity take MIT. Contributions are
accepted under both.

Alternative if a single licence is preferred: Apache-2.0.

## Decision
`MIT OR Apache-2.0`.

- Repository root gets `LICENSE-MIT` and `LICENSE-APACHE`;
  `Cargo.toml` declares `license = "MIT OR Apache-2.0"`.
- Inbound licensing of contributions is made explicit in three places:
  1. `README.md` (and `CONTRIBUTING.md`) contain the standard clause:

     > Unless you explicitly state otherwise, any contribution
     > intentionally submitted for inclusion in the work by you, as
     > defined in the Apache-2.0 license, shall be dual licensed as above,
     > without any additional terms or conditions.

  2. Every commit carries a `Signed-off-by:` line (`git commit -s`), i.e.
     the contributor certifies the
     [Developer Certificate of Origin](https://developercertificate.org/)
     ("…I have the right to submit it under the open source license
     indicated in the file"). Pull requests without sign-off are not
     merged.
  3. Apache-2.0 §5 itself makes contributions submitted for inclusion
     fall under Apache-2.0 unless stated otherwise (and GitHub's terms of
     service contain a similar inbound = outbound rule).

## Consequences
- Each contributor grants the Apache-2.0 §3 patent licence for their
  contribution at the time of contributing; users who receive the
  software under Apache-2.0 can rely on it.
- The patent *retaliation* clause is weaker than with Apache-2.0 alone:
  someone suing over patents could claim to use the code under MIT only,
  which has no patent clause to terminate. Accepted as theoretical for
  this project.
- No contributor licence agreement (CLA) is needed.
