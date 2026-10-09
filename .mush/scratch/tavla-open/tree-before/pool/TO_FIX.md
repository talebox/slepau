# TO_FIX.md — pool

The deliberate deferrals from the 2026-08-24 audit (everything else it
found was fixed the same session and is pinned by tests; the record
lives in git history with the fixes).

1. ~~**Streaming seal/restore (P1).**~~ **Done 2026-08-28.** Both paths
   stream now, no format change: seal is `Pool::snapshot_reader(impl
   Read)` over `chunker::cut_stream` (fastcdc `StreamCDC`, same cuts —
   pinned by `a_streamed_snapshot_is_the_buffered_one`), folders pack
   through `tree::pack_dir_reader`; restore is
   `Pool::restore_head_reader[_by]` + `tree::unpack_reader`, one chunk in
   memory at a time. The byte-slice APIs stay and share the same one seal
   loop / one reassembly (`pack_dir`, `unpack_into` and
   `restore_head_by` delegate); the CLI's `seal <dir>` and `--decrypt`'s
   materialize are streamed end to end.
2. **Re-seal CPU on unchanged corpora (P2).** Dedup detection requires
   producing the ciphertext, so every cadence zstd+AEADs the full corpus
   to discover nothing changed. The keyed-blake3 nonce is already a PRF
   over the plaintext chunk — a local, non-authoritative
   `nonce → address` index would let stable data skip sealing at zero
   protocol cost.
3. ~~**Batch `Placer::holds` (P4).**~~ **Done 2026-08-28.**
   `Placer::holds_batch(&[Address], &Node)` exists, default-implemented
   as the scalar loop (same answers, same order — pinned by
   `the_batch_census_is_the_scalar_one`); a wire that can batch
   overrides it, and heal may adopt it when one does. gc/heal still
   re-unseal every kept manifest per pass (fine at family scale).
4. **Memory hygiene.** No zeroization of `FamilyKey`, passphrases,
   derived argon2 keys (`zeroize` is the standard cheap answer); the
   family key is used raw as both the blake3 PRF key and the ChaCha key
   — conventional practice derives two subkeys. Format-affecting; batch
   with the next seal-format bump.
5. **Escrow envelope AAD.** `names`/`created` are still outside the
   AEAD; the post-decrypt comparison closes the practical attack.
   Folding them into `binding()` properly is a v2-envelope change — do
   it at the next format bump, with length-prefixed fields like
   `signing_payload`.
6. ~~**GC vs boot-order.**~~ **Done 2026-08-28.** The fence is in `pool`
   now: a placement doc on disk (`fed/doc.json`, `FED_DOC_FILE`) that no
   `Pool::enroll` has applied to the handle gates every gc deletion —
   `GcSkipped::DocUnapplied`, marking still runs, exactly like the
   freshness gate. Any doc delivery lifts it (`talebox`'s `Node::at`
   already does at boot); a box with no doc is unaffected. Pinned by
   `gc_will_not_sweep_under_an_unapplied_placement_doc`.
7. **`draw`'s -inf corner.** For ~2⁻⁵³ of addresses the rendezvous
   fraction rounds to 1.0 and scores `-inf` — deterministic everywhere,
   order stays total, and fixing the arithmetic would migrate every
   pinned placement. Documented at the site; not worth a migration.
8. **Channel head spam.** With no high-water, carrier-signed junk heads
   accumulate as files until retention; readers skip them. Rate
   limiting is the wire's job (`common::gossip`), not the store's —
   noted here so the wire work remembers it.
   **Correction 2026-09-06:** "readers skip them" was `Channel::read_down`
   only. GC's mark was strict — `Pool::gc` marked via `blobs_of(signed)?`,
   which errors `NotFound` on the junk manifest — so one junk head made
   every subsequent `gc()` fail before sweeping (POOL-2, robustness
   2026-09-06).
   **Fixed 2026-09-07 (POOL-2):** the mark is junk-tolerant for channel
   heads — `Pool::resolve_carried` skips a carrier head it can't follow
   and counts it in `GcResult::unresolvable`; owner heads stay strict.
   A channel head's `secs` moves neither the reference clock nor the
   freshness gate, and a head that has sat unresolvable for a whole grace
   window (file mtime, not `secs`) is forgotten, so junk really does age
   out. `Channel::vet` judges a channel head off the wire or a pocket
   before it lands (`talebox::fed::Node::take_head`): resolvable-and-wrong
   is refused, unresolved lands as pending. Pinned by
   `tests_release.rs::a_junk_carrier_head_never_freezes_gc`,
   `a_carrier_heads_clock_never_moves_the_freshness_gate`,
   `an_unresolvable_carrier_head_is_forgotten_after_the_grace_window`,
   `a_carried_channel_head_is_vetted_before_it_lands`. Rate limiting is
   still the wire's job.
   **2026-09-07 (POOL-5):** "owner heads stay strict" now means the
   sweep *freezes* rather than fails — the first owner head this box
   can't believe (bad bytes, a bad signature, a key nothing ever
   enrolled here) holds every deletion as `GcSkipped::UnbelievableHead`,
   marking still runs, and the pass warns with the path.
   `<pool>/enrolled.json` remembers every key a doc ever enrolled, so an
   unenrolled node's history still reads. Channel heads keep the
   tolerance above.
9. **The head lock is `flock`-backed now (2026-09-07, POOL-3).**
   `store::DirLock` holds an exclusive `rustix` flock on the pool root
   around every head accept, and every atomic write has its own
   `<name>.<pid>-<n>.part`. ~~The two small cross-process ledgers that
   still do a whole-file read-modify-write without it — `HealLedger`
   and `Boots` (POOL-7/8) — should take `DirLock::take(pool_root)` when
   they are touched.~~ **Done 2026-09-07 (POOL-7):** `HealLedger` is
   folded under the pool lock at the end of a pass
   (`Pool::fold_heal_ledger` — the fold only, never the minutes of round
   trips a pass spends), and `Boots` under the binary folder's own lock
   (`Updater::hold`, taken by every public entry). Pinned by
   `tests_place.rs::two_heal_passes_finishing_together_lose_no_sighting`
   and `tests_release.rs::two_updaters_over_one_folder_never_both_flip`;
   `Heads.pool` keeps the root for the same reason.
