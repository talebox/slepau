# TO_FIX.md — pool

The deliberate deferrals from the 2026-08-24 audit (everything else it
found was fixed the same session and is pinned by tests; the record
lives in git history with the fixes).

1. **Streaming seal/restore (P1).** `tree::pack_dir` + `snapshot(&[u8])`
   + `restore_head_by` hold whole datasets in RAM (~2× folder size at
   pack) — against the crate's own "multi-GB `MEDIA_FOLDER` on Pi-class
   hardware" brief; `Budget` caps work, not memory. fastcdc has a
   streaming variant and chunks seal independently, so a
   `snapshot_reader(impl Read)` needs no format change. The biggest
   remaining item; do it before multi-GB media folders are real.
2. **Re-seal CPU on unchanged corpora (P2).** Dedup detection requires
   producing the ciphertext, so every cadence zstd+AEADs the full corpus
   to discover nothing changed. The keyed-blake3 nonce is already a PRF
   over the plaintext chunk — a local, non-authoritative
   `nonce → address` index would let stable data skip sealing at zero
   protocol cost.
3. **Batch `Placer::holds` (P4).** Heal is one RPC per (blob, node);
   add a default-implemented batch method to the trait before a real
   wire calcifies the shape. gc/heal also still re-unseal every kept
   manifest per pass (fine at family scale).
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
6. **GC vs boot-order.** gc marks only from heads verifying against the
   currently-enrolled set, which resets to `[own key]` at boot; "apply
   the placement doc before the first gc" is a load-bearing ordering
   that lives in `talebox` boot and is not enforced by `pool` itself.
   The freshness gate shields the common case; worth an explicit fence
   if boot ever reorders.
7. **`draw`'s -inf corner.** For ~2⁻⁵³ of addresses the rendezvous
   fraction rounds to 1.0 and scores `-inf` — deterministic everywhere,
   order stays total, and fixing the arithmetic would migrate every
   pinned placement. Documented at the site; not worth a migration.
8. **Channel head spam.** With no high-water, carrier-signed junk heads
   accumulate as files until retention; readers skip them. Rate
   limiting is the wire's job (`common::gossip`), not the store's —
   noted here so the wire work remembers it.
