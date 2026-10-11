# the transcription payload — a listen, and the words it keeps

> **Status: the artifact's home landed 2026-10-10; the shape is owed.** A
> listen's words live as a **derived version** of the recording now
> (`<home>/cache/derived/`, `c6487388`), with a bounded head still in the row —
> but everything below the home is what §6 of the retired `lanli_plan.md` asked
> for and it did not fold anywhere. This file is that section's home. What
> owns what: `docs/lanli.md` is the library's record, `docs/kurji.md` the loop
> and the store, `docs/kurji_planner.md` the conversion planner; this owns the
> one artifact the listen lands and the projections owed off it.

A recording is heard once, and what comes back is kept whole; every other shape
a person or a model is shown — plain text, markdown, subtitles — is a
**lossy projection** of that one artifact. Never a second model call for a
format. The measurements below are why this design exists: one says the
truncation we ship has no cost argument behind it, another says there is
nothing to choose between the shapes the transcriber can answer in, and the
last says a cue's edge is the server's, not a sentence's.

## One listen, one model step

The listen is **one model step** and it produces the **canonical** artifact, the
fullest form of the words. Every other shape is derived from it, cheaply and
locally — the canonical is not re-asked of a model to get text, and text is not
re-asked to get captions.

**The canonical is WebVTT with cues** — the fullest shape that is also a
serving format, so a `<track>` plays it the day captions exist. Plain text,
markdown and subtitle shapes are its lossy projections.

Measured 2026-10-10 on the household box: its whisper-server answers **both**
`vtt` (cue timings) and `verbose_json` (per-word `words[]`) on the same one
call — so nothing has to choose, and per-word timings are free wherever a
player wants them. They are not carried in the canonical: nothing consumes
them, `vtt` alone already has the cues, and `verbose_json` stays the road back.

## A cue is the transcriber's, and silence lies

Two probes, and they disagree in the way that matters. On a one-second
**silence**: `00:00:00.000 --> 00:00:29.980` saying `" Thank you."` — whisper
invents words on silence and stamps them with the 30-second window. On **4.77
minutes of real speech** (a synthesised utterance, 13.7 MB of 24 kHz mono, one
request): **67 cues, sentence-sized** (`00:00:00.000 --> 00:00:04.500`, then
`00:00:05.140 --> 00:00:10.100`), covering the file to `00:04:50.740` with no
truncation, in **4.27 s** — so a cue is the speaker's sentence when there is
speech, and the window only when there is not. Two consequences:

- an **empty excerpt is *no words*** — `slepau/lanli/src/hear.rs::NOTHING_HEARD`
  — and never a refusal about the file; and
- **`around=<mm:ss>` finds its window by the cues**, which is what they are
  for, but a cue that spans a whole 30-second window is the mark of transcribed
  silence, and the row's head must not be built from one.

## What it costs — the measurement that reframed it

**≈0.56 s of wall clock per minute of speech** on a short clip, and **≈0.90 s
per minute end to end** on the long probe above (4.27 s for 4.77 minutes,
including a 13.7 MB upload and the 24 kHz → 16 kHz resample) — so an hour is
somewhere under a minute, and the per-request overhead is what separates the two
numbers rather than the decoding. **A long body is not a problem**: the whole
probe went in one request and came back whole.

**The door is the house's own ASR (decided 2026-10-10).** The listen dials
**`tiny-asr`** on the household's model server (`POST /v1/audio/transcriptions`,
the row `models.hear` binds) rather than the whisper box above: it is
implementing faster decoding and **cue-forced alignment**, so parity with those
numbers is expected rather than hoped. Measured on the same 4.77-minute file:
**20.7 s warm** (4.4 s per audio-minute, 24.0 s cold), answering `vtt`,
`verbose_json`, `srt`, `json` and `text` — but its cues are the model's **28-second
windows** (10 of them over the file), and `verbose_json` carries `duration` and
`segments` with **no per-word timings**, so the sentence edges a caption and
`around=<mm:ss>` want are exactly the alignment work to come. The whisper
measurement stays what it is: the comparison, not the door.

**Only the alignment changes how a cue is read.** Until it lands, a cue from
this door is a window ("Part one: …" four sentences deep), so the row's head is
built from the text and never from a cue's span, and `around=<mm:ss>` places its
window by arithmetic rather than by trusting an edge.

**The pipeline has never actually run on that box**, and the truncation we ship
was never a cost decision: a listen asks for the
first **60 seconds** (`slepau/lanli/src/hear.rs::EXCERPT_SECS`, spent at
`slepau/kurji/src/derive/pass.rs`) and the row keeps at most **1500 characters**
(`hear::TEXT_MAX`) in `Facts.heard` (`slepau/lanli/src/db/facts.rs`). A two-hour
hearing is described by its first minute, and its first minute's silence is a
final refusal about the whole file — the thing to end, because an hour of speech
is half a minute of 3080.

## Where the words live — the home that landed

A derived artifact is a **version**: keyed `@<kind>:<of>` off the artifact it
came from (`slepau/kurji/src/db/version.rs::derived`; `kind` names what it is,
`of` the constraint it inherits). Files live in `<home>/cache/derived/`
(`slepau/kurji/src/lib.rs::derived_folder`), written `part → fsync → rename`
before the row lands, counted by the budget and taken by a record's delete
(`slepau/kurji/src/ends.rs::remove_media_files`). That is the home §6 asked for,
and it landed in `c6487388`.

What names a listen today: the transcript is `VersionString::derived("hear",
hear::HEAR_VERSION)` — `@hear:lanli-hear-v1` — landed by the listen's
`SpendKind::keep` hook (`slepau/kurji/src/derive/pass.rs`, mime `text/vtt`),
with the head still in the row; the listen's own excerpt is
`@hear:excerpt:<secs>` beside it (`slepau/kurji/src/derive/bytes.rs`). What that
artifact *holds* is the next section's owed half.

## Projections inherit the base's capability constraint

A projection — plain text, markdown, subtitles — is a cheap version whose key
**inherits the base's capability constraint**: `VersionString::derived(kind,
of)` takes `of` from the artifact it projects, so a projection carries no
capability of its own and never parses as a media version — which is what keeps
it off the wire and out of the planner's space. Nothing serves a key that lies
about what it holds.

Projections are **not generated on the read path**: there is no immutable url
for one, no range serving, and a read would re-project megabytes. A build whose
input is another artifact already has its precedent — `Plan::ServeExisting`
(`slepau/kurji/src/db/plan.rs`), executed as a hard link under the new key.

## Once per (record, capability, box)

Once means **once per (record, capability, box)** — a replica re-derives, as the
vector sidecar does. The key names the **capability and its contract version,
never the vendor**: `models.*`'s row name is a mutable binding and can be empty,
so a changed model must invalidate rather than inherit. The listen's own input
hash is `blake3(models::HEAR ‖ HEAR_VERSION ‖ b3)` (`hear::input_hash`), and
`smuni::judgment::key_for`/`in_force` is the rule every read asks — a swapped
`models.hear` finds the words under the same key and they are not one.

## The row carries the head; the artifact carries the words

The row keeps a bounded head — `Facts.heard`, ≤1500 chars — so **search**,
**near-dup** and the **group prompt** keep reading a bounded input (the judge
prompt caps it further at `HEARD_CAP` = 240, `slepau/lanli/src/judge.rs`), while
`read`, the Inspector and the player reach the artifact for the whole of it.
Everything the library does with the words today wants a head; nothing consumes
the whole.

## `read` grows a window, and says the model has no ears

`around=<mm:ss>` is what cue timings buy and a text blob cannot: a window into
the artifact, not just a line or byte slice. And the tool description should say
outright that the model **has no ears** — no chat row carries `audio>text`
(`config/knobs.toml`'s cap table names it and binds `models.hear`, a
transcriber; the chat bindings are `text>text`), so only words can be handed
over and never a file to listen to. Today `read`
(`slepau/tavla/src/tools/read.rs`) slices lines and bytes and answers a picture,
a video or a song with what the household already knows — no `around`, and the
description is silent on ears.

## The player's caption seam already exists

`web/apps/kurji`'s player renders an empty `<track kind="captions">`
(`Player.svelte`), so pointing it at `@hear:lanli-hear-v1` is what makes the
canonical's choice pay off. `web/apps/play` has no such seam and is not this
work.

## The look of a video is the other half

A **storyboard sheet** (`sprite=160`) is a canonical artifact covering the whole
media for one vision call — kurji already builds it
(`docs/kurji_planner.md` §Transforms, `slepau/kurji/src/db/plan.rs::sprite_interval`),
where today the librarian sees a single poster. It is a worse look than a good
poster for a short clip and a far better one for a long recording — a trade to
take deliberately rather than by default, and the same one-listen argument as the
words.

## What is not built

All of the shape above is owed, except the home the words already have. Each
piece and what it would touch:

| piece | would touch |
|---|---|
| the VTT body — the artifact is landed from the plain `{text}` reply, so it holds the head's words under a `text/vtt` name and no cues | `slepau/kurji/src/derive/pass.rs` (the `hear` kind's `ask`/`keep`: ask `response_format=vtt`), `slepau/lanli/src/hear.rs` (its parse, `HEAR_VERSION`) |
| the whole recording instead of the first minute | `hear::EXCERPT_SECS`, the excerpt render in `slepau/kurji/src/derive/bytes.rs` |
| projections (text, markdown, subtitles) as versions | `slepau/kurji/src/db/version.rs` (`derived`), the executor's link path |
| `around=<mm:ss>` and the "no ears" sentence in `read` | `slepau/tavla/src/tools/read.rs` |
| the `<track>` src — wiring the caption seam to the artifact | `web/apps/kurji/Player.svelte`, the record's derived-version url |
| the storyboard sheet as the look | the look pass in `slepau/kurji/src/derive/pass.rs`, `plan::sprite_interval` |
