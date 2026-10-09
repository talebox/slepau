# vreji

The plan of record is `docs/ui/vreji.md` — vreji is
the caretaker's room: one screen, three bands (Safe, Watched, Alive), and
no levers. The writers' half of the contract is the recording rulebook
there; the readers' half is four endpoints:

- `GET /query` — counts over the ip-log, grouped and bucketed.
- `GET /series` — the node records (`pool_seal:<dataset>`, `fed_beacon`, `node_disk`,
  …), bucketed and aggregated.
- `GET /records` — the raw feed, newest first, with a `before` cursor.
- `GET /safety` — the verdict (`src/safety.rs`).

Every record the box writes funnels through `common/src/vreji.rs` — one
batching writer, two schemas (the ip-log's `ssUUs` and the node record's
`UUUUU`). A retired spelling is not read: a key is its own only name and the
`u…` shape is not an ip record (the compatibility rule, `docs/timeline.md`).
