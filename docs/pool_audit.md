# Pool audit — sealed storage, 2026-08-24

A deep dive on the `pool/` crate (~11K lines) plus its consumers (`common`,
`talebox`, `client`). Four parallel passes: core (store/seal/chunk/place/
gc/heal), heads/escrow/scrub, release, and the exit hatch + CLI. The audit
found three systemic habits behind most findings — no serialization of
concurrent writers, I/O errors conflated with absence exactly where deletion
is authorized, and the `.part`-then-rename dance hand-rolled five times,
never with an fsync and sometimes not at all.

**Most of it was fixed the same session** (see the table); the workspace
compiles clean, `cargo fmt --check` passes, and the pool suite grew from 77
to 99 tests, all green, with the talebox it-suite (81) green on top.

Severity legend: **data-loss** (bytes or keys could be lost or destroyed),
**correctness** (wrong, latent or narrow), **polish** (noise, drift, DX).

## Fixed this session

| # | Sev | What | Where | Fix |
|---|-----|------|-------|-----|
| F1 | data-loss | GC could sweep a blob a concurrent snapshot just dedup-hit (dedup never refreshed mtime, so the "young blob" gate didn't see it) | `store.rs`, `lib.rs` | `Store::put` on a dedup hit touches mtime; the snapshot chunk loop routes every chunk through `put`. Pinned by `a_blob_a_put_just_re_referenced_is_not_sweepable`. |
| F2 | data-loss | An unreadable head file read as nonexistent — gc's mark set silently shrank and swept its blobs; same class in `high_water()`, which read any I/O error as `seq 0` and disarmed anti-rollback | `head.rs` | `load()`/`high_water()` distinguish ENOENT (skip/default) from everything else (hard error). gc/`latest` error instead of guessing. Pinned by `an_unreadable_head_is_an_error_not_an_absence`, `an_unreadable_high_water_never_reads_as_seq_zero`. |
| F3 | data-loss | Nothing serialized head writers: two accepts/snapshots could both sign seq n+1 and the second rename silently replaced a durably-accepted head | `head.rs`, `lib.rs` | A writer `Mutex` in `Heads`; `accept_next(dataset, want_seq, sign)` takes the seq, signs and accepts in one critical section (sealing happens before the lock, so it's held for ms). Pinned by the concurrent-snapshot extension of `heads_only_move_forward`. |
| F4 | data-loss | `.part`-then-rename ×5, no fsync anywhere (power loss could leave complete-looking garbage); `escrow.json` and the exit hatch's `index.json` skipped the dance entirely | `store.rs` + all callers | One `store::persist` (fsync file, rename, fsync dir; unix mode at creation) with `write_atomic`/`remove_ok` wrappers; every small-file write in the crate routed through it. |
| F5 | data-loss | `escrow open --out keys/` silently clobbered live keys — opening a stranger's kit destroyed the family key and everything sealed under it | `escrow.rs`, `cli.rs` | `write_into` refuses (all-or-nothing, before the first byte) when a destination exists with different bytes; identical bytes no-op; `--force`/`overwrite_into` is the override. |
| F6 | data-loss | First-boot escrow persisted *before* the human typed `yes` — an unconfirmed ceremony left pool object #0 sealed under a passphrase nobody wrote down, silently, forever; the error text suggested `escrow seal --force`, a flag that doesn't exist | `talebox/first_boot.rs` | `escrow_put` after confirmation (an unconfirmed ceremony now leaves nothing, so the next boot re-runs it fresh); strings fixed. |
| F7 | data-loss | The printed restore ceremony didn't parse (`--kit` flags that don't exist, on the worst possible day) | `talebox/first_boot.rs`, `doc.rs`, `cli.rs` | Strings fixed to the real grammar; `drill`'s kit made positional so all kit paths share one shape; ceremony templates extracted and **pinned by a test that parses each printed command against the actual clap grammar**. |
| F8 | data-loss | The GC mark-peek used `#[serde(default)]` — a future release format would parse as "no artifacts", gc marks nothing, artifacts swept while the doc refuses to load | `release.rs` | `Option<Vec<…>>`, no default: absent/renamed errors, so gc freezes deletion (safe direction); empty is an answer. Pinned by the mark-peek freeze test. |
| F9 | correctness | Anyone could carrier-sign a `release_*` head at `seq u64::MAX` and wedge the channel forever (the high-water is monotonic, `forget` never lowers it); junk at the tip also wedged `read`/`check`/`publish` | `head.rs`, `release.rs` | Channels no longer keep a high-water — their rollback protection is the root-signed doc's seq bound to the head's at read. Accept is first-writer-wins per seq (replay = no-op). `latest()` walks newest-first to the first *believable* release; `publish` signs at newest-believable+1 via `snapshot_at` and jumps carrier spam. Pinned by the wedge tests. |
| F10 | correctness | `Channel::put` detected the publish race only *after* the head was durably accepted — a mismatched head froze the channel including `publish` itself | `lib.rs`, `release.rs` | `Pool::snapshot_at(…, seq)` refuses `StaleSeq` under the writer lock before any head lands; publish/rollback share one `sign_and_put` with bounded retries. |
| F11 | correctness | A torn-but-renamed `talebox.next` could be promoted and exec'd (no fsync, and `promote` checked only `is_file()`); `promote`'s half-swap and `roll_back`'s state-after-disk ordering left unrecoverable middles | `release.rs` | `write_next` via `persist`; `stage` records version+digest (`talebox.next.json`), `promote` refuses a version mismatch and re-hashes before renaming, self-heals a half-swap on entry; `roll_back` writes boots first and refuses a kept file the state can't name. Pinned by `promote_renames_nothing_it_cannot_verify`. |
| F12 | correctness | `Retention::from_str` panicked on a multi-byte last char — reachable through serde in the placement doc, *before* signature checks | `scrub.rs` | Char-boundary-safe parse → `PoolError::Format`. Pinned with `"12µ"`/`"90д"`. |
| F13 | correctness | `Store::get` mapped every read error to `NotFound` (scrub then called an EIO blob "corrupt") | `store.rs` | ENOENT → `NotFound`, the rest → `Io`. |
| F14 | correctness | One unreadable manifest aborted the whole heal pass (heal only *adds* copies — aborting is the unsafe direction) | `lib.rs`, `scrub.rs` | `reachable_lenient()` skips-and-counts (`unreadable_heads` on Heal/Scrub results); gc keeps the strict twin and still errors. Pinned by `heal_survives_an_unreadable_manifest_and_gc_refuses_to`. |
| F15 | correctness | `worst_copies = 0` meant both "checked nothing" and "a blob at ZERO copies" — the safety screen ignored the one number it exists for | `scrub.rs`, `talebox/heal.rs` | Contract: meaningful only when `checked > 0`; talebox's screen gates on `checked` and logs zero-copies at error level, loudest line in the module. Pinned by `heal_reports_a_blob_at_zero_copies_as_zero`. |
| F16 | correctness | Key files world-readable for a moment (write then chmod), in `pool::seal::write_key` and duplicated in `client/secret.rs` | `seal.rs`, `client/secret.rs` | 0600 at creation via `persist`/`OpenOptionsExt`, atomically; leftover parts with stale modes removed first. |
| F17 | correctness | Escrow: a doctored envelope could declare ~256 GiB argon2 `m_cost` and OOM the recovery box before any authenticity check; the cleartext `names`/note were malleable ("this kit holds nothing useful") | `escrow.rs` | KDF params capped at 8× `Kdf::hostile()` (refused as tampered-with, before deriving); after decrypt, the envelope's `names` must match the decrypted map. Both pinned. |
| F18 | correctness | Scrub reported "clean" while a *deleted* (not corrupted) chunk made restore fail | `lib.rs`, `scrub.rs` | `Pool::scrub` computes reachable-minus-present into `ScrubResult.missing`; `is_clean()` now means restorable. Pinned by `scrub_sees_a_blob_that_is_simply_gone`. |
| F19 | correctness | `RootKey::load_or_mint` on a verifier node minted a fresh secret and overwrote the family's `release.pub`, silently detaching it from the real publisher; `stage` destroyed a previously-staged verified binary before checking the new one could land; `sweep_partials` reaped another live process's in-flight parts | `release.rs`, `store.rs` | Mint refused over a lone `release.pub`; `stage` verifies fetched bytes before touching the staging area; the sweep only reaps parts older than an hour. All pinned. |
| F20 | correctness | Exit hatch: `--as-of` silently dropped datasets (log-only); an unreadable escrow was reported as "none — run `escrow seal`" (advice that invalidates the card in the safe); one stray `.json` in `heads/` aborted `verify` with a bare error instead of a named PROBLEM line | `exit.rs` | Skips land in `ExportReport` (explicitly-named datasets error); escrow "exists but can't be read" is its own report state; verify itemizes strays/corrupt escrow and keeps going. All pinned. |
| F21 | polish | Duplication: the atomic-write dance ×5, `Blobs` re-implementing `Store` (already diverging on `.part`), `remove`-with-NotFound-ok ×2, the impossible "key is not 32 bytes" cipher branch ×4, the keyring list ×2 (drifted — first-boot kits were missing the APK signing keys), `publish` vs `roll_the_head_back` | throughout | `store::persist`/`write_atomic`/`remove_ok`; `Store::read_only` replaces `Blobs`; `seal::cipher`; `pool::default_keyring()` is the one list (first-boot kits now carry the APK keys); `sign_and_put` is the one publish spine. |
| F22 | polish | API/CLI simplification | `lib.rs`, `cli.rs`, `escrow.rs`, `release.rs` | `escrow_seal_with` → `pub(crate)` (public API is `escrow_seal`); first boot uses `escrow_seal` + `default_keyring`; `named_secrets` lost its dead `pool` param; one positional grammar for every kit path; `Pool::rank` alias removed; `Gate` finally publishable (`PublishOptions.gate`) instead of implemented-but-unreachable; `Updater::stage` refuses non-Node kinds; import refusals name keys by 8 hex chars, not 64×2. |
| F23 | polish | `SealStats.secs` (and Scrub/Heal `secs`) documented as cost but held a start timestamp; `Heads::stage` warned forever about its own steady state; `latest()` verified the entire retained history (~100 sig checks) per call; import was O(H²) | `lib.rs`, `scrub.rs`, `head.rs`, `exit.rs` | Renamed `started_secs` (consumers updated); warn → info; `latest`/`latest_by` read newest-first (one verification typical, exploiting the zero-padded names at last); import classifies via one targeted read + `accept`. |

Other invariants newly pinned while fixing: empty snapshot round-trips;
hostile tree header (`../escape`) refused by `unpack_into`; torn `index.json`
refuses with the printed fix; fresh `.part` files survive a second process's
open; channel seq 0 refused; canary→stable replay at a matching seq refused;
gated release round-trip.

## Open — deliberate deferrals

1. **Streaming seal/restore (P1).** `tree::pack_dir` + `snapshot(&[u8])` +
   `restore_head_by` hold whole datasets in RAM (~2× folder size at pack) —
   against the crate's own "multi-GB `MEDIA_FOLDER` on Pi-class hardware"
   brief; `Budget` caps work, not memory. fastcdc has a streaming variant
   and chunks seal independently, so a `snapshot_reader(impl Read)` needs no
   format change. The biggest remaining item; do it before multi-GB media
   folders are real.
2. **Re-seal CPU on unchanged corpora (P2).** Dedup detection requires
   producing the ciphertext, so every cadence zstd+AEADs the full corpus to
   discover nothing changed. The keyed-blake3 nonce is already a PRF over
   the plaintext chunk — a local, non-authoritative `nonce → address` index
   would let stable data skip sealing at zero protocol cost.
3. **Batch `Placer::holds` (P4).** Heal is one RPC per (blob, node); add a
   default-implemented batch method to the trait before a real wire
   calcifies the shape. gc/heal also still re-unseal every kept manifest
   per pass (fine at family scale).
4. **Memory hygiene.** No zeroization of `FamilyKey`, passphrases, derived
   argon2 keys (`zeroize` is the standard cheap answer); the family key is
   used raw as both the blake3 PRF key and the ChaCha key (conventional
   practice derives two subkeys — a format-affecting change, batch it with
   the next seal-format bump).
5. **Escrow envelope AAD.** `names`/`created` are still outside the AEAD;
   the post-decrypt comparison (F17) closes the practical attack. Folding
   them into `binding()` properly is a v2-envelope change — do it at the
   next format bump, with length-prefixed fields like `signing_payload`.
6. **GC vs boot-order (audit L10).** gc marks only from heads verifying
   against the currently-enrolled set, which resets to `[own key]` at boot;
   "apply the placement doc before the first gc" is a load-bearing ordering
   that lives in `talebox` boot and is not enforced by `pool` itself. The
   freshness gate shields the common case; worth an explicit fence if boot
   ever reorders.
7. **`draw`'s -inf corner.** For ~2⁻⁵³ of addresses the rendezvous fraction
   rounds to 1.0 and scores `-inf` — deterministic everywhere, order stays
   total, and fixing the arithmetic would migrate every pinned placement.
   Documented at the site; not worth a migration.
8. **Channel head spam.** With no high-water, carrier-signed junk heads
   accumulate as files until retention; readers skip them. Rate limiting is
   the wire's job (`common::gossip`), not the store's — noted here so the
   wire work remembers it.

## What's done well (unchanged by the fixes)

Ciphertext addressing makes every holder keyless-verifiable, re-hashed at
every door. The SIV-style keyed-nonce seal is sound — deterministic where
dedup needs it, outsider confirmation attacks closed and tested.
`signing_payload` is properly domain-separated and length-prefixed with a
real backward-compat story. Head-file-before-high-water crash ordering; the
gc freshness gate failing toward keeping data including the backwards-clock
case; the heal hysteresis ledger pruned only on complete passes; escrow's
KDF params bound as AAD with the downgrade tested; generated-only
passphrases over a verified-unique 7776-word list; `FromTheFuture` peeked
before parse. The test names read as an invariant catalog, and the
user-facing text (drill, verify, ceremony) is the best in the repo.
