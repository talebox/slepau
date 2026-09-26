# The family — implementation waves

How the record (`docs/family.md`, spec `docs/doc_format.toml`) and the
engine (`docs/replication.md`) landed: one serial bootstrap, then waves of
agents with disjoint write sets. This is the record of a closed set — which
wave put which layer in the tree — not a plan; the facts it names live in
the docs and the code it points at.

> **Status: Waves 0–3 landed 2026-09-11; the live receiver (C1/C2) and
> C4's routing deletions landed 2026-09-12** (`stage`/`demote`/`fenced`
> stayed for the one-writer path — `docs/replication.md`, "The pool under
> replication") — `docs/testing.md`'s two-node row carries the run status.
>
> **Superseded on 2026-09-11:** the "Old records keep reading" rule, for
> pre-`family.md` spellings only. The cutover is a clean install, so that
> compatibility code is deleted, not kept; the record itself is the
> compatibility floor from here on.

## The wave map

| wave | what landed | where it lives |
|---|---|---|
| Wave 0 | the record's vocabulary in code: `Doc`/`Box`, `facts`/`blobs`/`write`/`history`, and `check`'s refusals | `common/src/federation.rs` |
| Wave 1 | each subsystem reading the new fields: placement counts households, doors versus holders, `doc show` and first boot, the join ceremony, the safety screen | `pool`, `slepau/talebox/src/web`, `slepau/talebox/src/fed`, `slepau/vreji/src/safety.rs` |
| Wave 2 | the fold contract: the log unions, marks go per author, the fold is pure | `common/src/spine`, `pool/src/head.rs`, `slepau/talebox/src/union.rs` |
| Wave 3a | chunk: deterministic fold, conflict copies by op id, tombstones | `slepau/chunk/src/db/fold.rs`, `slepau/chunk/src/db/conflict.rs` |
| Wave 3b | auth: one key per box for sessions, the roster fold, the growing revocation watermark | `slepau/auth/src/db`, `slepau/auth/src/fed.rs` |

The cells that prove waves 2–3 are the engine floors in `test matrix`
(`docs/testing.md`).

## The rules that outlived the waves

- **No slice deletes a mechanism whose replacement has not landed.** The
  prefix world is gone; stage, demote and the fence survived as the
  one-writer path (`docs/replication.md`).
- **One file, one owner per wave; the record is one artifact with one
  owner** (`common/src/federation.rs`). Later slices consume its methods,
  and a slice that believes the type is wrong reports that instead of
  editing it.
- **Placement arithmetic never moves.** A vocabulary change must not
  re-place one address: `pool/src/tests_place.rs`'s
  `rendezvous_placement_is_pinned` is the fixture and `talebox-place-v1`
  the prefix it pins.
- **What stays untouched through all of it** — the wire's messages, the
  pool's rendezvous/claims/scrub arithmetic, the recovery kit, the join
  ceremony's shape, the symmetric family key — is `docs/family.md`, "What
  this supersedes, and what stays".
