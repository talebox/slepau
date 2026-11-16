# the waveform, as numbers — kurji hands out the peaks, the UI draws them

> **Status: server half built 2026-10, swept 2026-11-01; the count is the recording's own since
> 2026-11.** A recording's face used to be a **baked PNG**: ffmpeg's
> `showwavespic`, rendered once per width asked, the colour in the bytes. So a
> gallery of sounds decoded every track again for every cell size, nothing
> could scrub, fill or animate, and the shape could never be restyled. The
> decision: **kurji hands out the numbers, the UI draws the waveform.** This is
> the server half — the artifact and one named door; the client is
> `web/common/utils/peaks.js` and `web/common/comps/Waveform.svelte`.

## The artifact — `@peaks:s1`, `buckets(secs)` bytes

A derived **version** of the recording, keyed like every other derived
artifact (`VersionString::derived`, `slepau/kurji/src/derive/peaks.rs`). `s1`
is the **recipe**, so a change to the maths invalidates rather than inherits
(the house rule: a changed recipe invalidates, never inherits).

The payload is one byte per bucket across the whole recording, and **how many
buckets is the recording's own length's answer**:

```rust
/// one bucket per quarter second, floored at 200 (a short clip deserves the
/// detail) and capped at 2000 (a long recording stops paying for shape nobody
/// can see) — deterministic in the record's own probed duration
pub fn buckets(secs: f32) -> usize  // clamp((secs * 4.0).round(), 200, 2000)
```

so a five-second voice note is **200 bytes** (the floor — a clip that short
deserves the detail, and it is still not twenty sticks), a four-minute song is
~960, and a twenty-minute recording is **2000** (the cap). The client spells
the same formula once (`web/common/utils/peaks.js::buckets_for`) and there is
no other source of the number on either side of the wire.

The fold, in order:

1. decode the audio only (`-vn`), downmix to **mono**, resample to
   **8000 Hz**, `s16le`;
2. sample `s` falls in bucket `s * buckets / total` — the brief's
   `[i*N/buckets, (i+1)*N/buckets)` written as one division; an empty bucket
   is 0;
3. a bucket is its `max(|sample|)` — the **peak**, not the mean (a mean draws
   a quiet track flat);
4. then `sqrt(peak / 32768)`, then `round(x * 255)` as a `u8` — the same
   perceptual curve the PNG's `scale=sqrt` used, so a byte means what it
   always meant (a quarter-amplitude sample is 128, not 64).

**Memory is bounded by the bucket array, never the recording.** ffmpeg's
stdout is read in a loop and folded as the bytes arrive
(`db/tool.rs::fold_stdout`, the streaming sibling of `tool::run`): three hours
of s16le is ~170 MB and a whole-file buffer would be exactly that.

**The bucket edges need the duration before the first byte arrives** (bucket
`i`'s range is a function of the whole recording's length), so the length is
the record's own **probe**: `Probe::duration`, rounded to the centisecond the
door reports. A recording the probe could not measure is left owed — drawing
against an invented length is a waveform that lies about where the sound is.

**The count is not stored in the bytes.** They are raw `u8`, one per bucket,
so both sides recompute the count from the record's own
`meta.probe.duration` — the same number the fold cut its edges from. That is
the invariant that makes a length check meaningful: `peaks::sized_for(len,
secs)` is `len == buckets(secs)`, and an artifact whose length disagrees was
drawn by an **older formula**, or for a recording whose **length has since
changed**, and is **stale**.

## Where it is produced

In the recording's own derivation: `derive::pass::peaks_pass`, on the pass's
blocking tail beside the free rungs (no model, no network — the box's own
ffmpeg over its own bytes, so it never waits on a household server's
wakefulness, and a whole track's decode never holds the async runtime).

**The version row is the queue.** A door's ask or a page's pre-warm writes the
row with no bytes (`DB::request_peaks`); the pass draws every row that still
has none, or whose artifact is missing or stale (`DB::peaks_owed`), and lands
the artifact the way every derived artifact lands — write, sync, rename,
**then** the row (`pass::land_artifact`). Idempotent by construction: a drawn,
fresh row is a stat and no work, and the second ask in a row never queues a
second build.

**Stale is owed, never served.** A row whose file is a length other than
`buckets(secs)` is not an answer:

- `ends::peaks` reads the file and checks `sized_for` before it serves it —
  a stale artifact falls through to the same road an undrawn one takes: the
  owner's ask puts the row back to owed and answers `202 + Retry-After`,
  everybody else gets `404 "Nothing there."`;
- `DB::request_peaks` treats a standing-but-stale row as owed (it is rewritten
  with `size = 0`, so the row *is* the queue again) and answers `true`, which
  is what nudges the loop;
- `DB::peaks_owed` lists it, so the pass redraws it into the right length.

The stale file is **ignored, then overwritten in place** — a read never
deletes an artifact (the pass owns the bytes, and a door is not a writer):
`land_artifact` writes the same `{id}@{key}` path and renames over it.

The **baked PNG stays**. It is still what the rare no-JS page and
`mediaSession` artwork use, and its conversion rung
(`db::INITIAL_VERSIONS`'s audio entry) is unchanged; peaks is *added* to the
upload's demand signal (`socket::prewarm_page`), never a replacement. It
counts against the cache budget like any version (evictable — it costs a
derivation, never a person's view), and **a delete takes it with the
recording**: it is a version, so `ends::remove_media_files` unlinks it exactly
as it unlinks a thumbnail or a transcript.

## The door

```
GET {prefix}/{id}/peaks
→ 200  application/json
{
  "v": 1,                       // the recipe's version; bump when the maths changes
  "buckets": 1117,             // the artifact's own count: buckets(secs)
  "secs": 279.32,               // the decoded duration in seconds, 2dp
  "scale": "sqrt-peak",         // how a byte maps to an amplitude
  "peaks": "<base64 of the 1117 bytes>"
}
→ 202 + Retry-After: 3          the owner's ask, while the build is queued or running
→ 404  "Nothing there."         no such record, not an audio record, not yours,
                                or the artifact on disk is stale
```

- **A derived artifact follows its source's visibility** — the record door's
  own rule, stated once (`ends::may_read`) and used by every derived door
  beside it. Whoever may read the record may read its face: a guest reads
  the waveform of a record whose owner published it (`Media::shared`) or one
  a publicly shared note claims (`DB::public_readable`); a logged-in member
  reads any record's, because this is **one household** and there has never
  been a per-record owner check for a person. "Not yours" answers as "not
  there" — the same `404` as an id nobody holds, so an id is never a
  credential. A video with a soundtrack is not an audio record either: its
  face is a frame, not an envelope.
- **Only the owner buys a build.** The record door's own bargain
  (`DB::public_version_path`): a read that is not the owner's is originals
  and *already-built* artifacts, never new work. So a cold record queues and
  answers **`202` + `Retry-After`** to its owner — a `404` there would be a
  lie, and the client has a `building` road for exactly this — while an asker
  who may read but does not own the record gets the artifact when it is drawn
  and "nothing there" when it is not. **No row is written and no derivation
  is asked for in a stranger's name**: the artifact appears when the owner's
  own ask (or the page's pre-warm) draws it, and the same URL improves from
  `404` to `200` that moment.
- **Every shape carries `Access-Control-Allow-Origin: *`** — the `200`, the
  `202` and the `404`s. The page that asks is sandboxed (`GET /page/{id}`,
  `chunk::ends::PAGE_CSP`), so its `fetch()` has an **opaque origin** and the
  browser refuses a response without the header *before* the gate is ever
  consulted. `*` is not a weakening: a cross-origin request carries no
  cookie, so the rule above still answers "nothing there" for anything
  private — the same bargain the record door already makes when it serves a
  shared record's bytes to a cookie-less request.
- `secs` is the same probed duration the fold cut its bucket edges from, so a
  client's playhead and the envelope measure one recording.
- **The record's name is not here.** The artifact's bytes do not change under
  its key, and a record's presentation facts (its name, its title) are what a
  per-record facts door answers — not something mixed into a content-addressed
  payload. The `peaks` body is the envelope alone.

## What the client does with the count

- **Its own count is a cap, not a target.** The client draws at most one
  column per two device pixels (`columns_for`, clamped `[120, 800]`), and
  never more columns than the payload has buckets (`columns_used`) — a
  staircase of repeated buckets is not detail, it is a lie about the data's
  resolution. The dial's point count is capped the same way (`ring_used`), so
  a short clip's ring is its own 200 points and a long one's fills the rim.
- **A cached payload stays coherent.** `buckets` is the payload's real count
  (not a constant), so a client holding bytes from an older build still maps
  its playhead over the right number of buckets and draws them at their own
  resolution — only denser than today's server would draw. It is never served
  a stale length by this box, so the two can only differ by age, never by a
  lie.

## What is not built

| piece | would touch |
|---|---|
| a waveform for a video's soundtrack (it is a frame's job today) | `derive::peaks`, the `is_audio` gate |
| changing the count's *formula* without a version bump (it is the recipe: `s2`) | `derive::peaks::RECIPE`, `peaks::buckets` |
