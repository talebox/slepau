# the transcription payload — a listen, and the words it keeps

> **Status: built 2026-10-10.** A recording is heard automatically for its
> first **ten minutes**, and by a person's own ask for the whole of it. The
> words live as a **derived version** of the recording
> (`<home>/cache/derived/`), the canonical is **WebVTT with cues**, plain
> text is a projection off it, and both **download** — the generic road is
> the artifact's own keyed URL, the human one is
> `/kurji/{id}/transcript.{vtt,txt}`. What owns what: `docs/lanli.md` is the
> library's record, `docs/kurji.md` the loop and the store,
> `docs/kurji_planner.md` the conversion planner; this owns the one artifact
> the listen lands and the projection owed off it.

A recording is heard once, and what comes back is kept whole; every other
shape a person or a model is shown — plain text, markdown, subtitles — is a
**lossy projection** of that one artifact. Never a second model call for a
format. The measurements below are why this design exists: one says the
truncation we shipped had no cost argument behind it, another says there is
nothing to choose between the shapes the transcriber can answer in, and the
last says a cue's edge is the server's, not a sentence's.

## One listen, one artifact

The listen spends **one model call per span** and lands the **canonical**
artifact, the fullest form of the words. Every other shape is derived from
it, cheaply and locally — the canonical is not re-asked of a model to get
text, and text is not re-asked to get captions.

**The canonical is WebVTT with cues** — the fullest shape that is also a
serving format, so a `<track>` plays it the day captions exist. Plain text is
its lossy projection: the same words, timings dropped. The parse is honest
about the two bodies a door may answer (`slepau/lanli/src/hear.rs::parse_reply`):
a WebVTT body with cues (the cues kept, their joined text the words), a
WebVTT body with none, and whisper.cpp's `{text}` json (one cue-less run).

## The cap is ten minutes, and it is a knob

The automatic listen hears **ten minutes** (`hear::EXCERPT_SECS` = 600),
one request. A recording longer than that is heard in full **only when a
person asks** — never on the cadence, on nobody's budget but the asker's own
action. The row keeps a bounded **head** still (`hear::TEXT_MAX` = 1500
chars in `Facts.heard`, `slepau/lanli/src/db/facts.rs`) and the **artifact
carries the words**; that split does not bend under a longer listen, because
the head is cut from the text (`hear::head`) and the artifact is written
whole.

## A long listen is spans, and the job resumes

A recording longer than one request's worth is walked in **spans** of
`hear::SPAN_SECS` = 120 seconds (`slepau/kurji/src/derive/pass.rs::full_hear_pass`,
`span_count`). The **span** is what makes a long job resumable: the door
measures a few seconds per audio-minute, so a two-minute span lands in well
under a minute and a failure costs that span, not the recording. The loop's
per-call deadline is deliberately generous — **half an hour**
(`pass::REQUEST_SECS` = 1800, raised from five minutes on 2026-10-14, because
a look at a text-dense screenshot is *minutes of generation* and the shorter
leash turned it into a transport error every sweep, so the picture was never
looked at and held the front of the queue). Each span is one model call;
its cues are shifted by
the span's own offset (`Cue::shifted`) and appended into **one** VTT
artifact.

The **span count lives in the version's row** (`VersionInfo::spans` /
`complete`, `slepau/kurji/src/db/mod.rs`; written by
`DB::record_hear_span`). A failure at span 40 of 60 resumes at 40: the
artifact the row names holds the spans already paid for
(`landed_cues` reads them back), and the next sweep appends from there
instead of spending the GPU again. Every span also lands the row's head and
the projection as it goes, so a half-heard recording is readable while it
finishes. A recording the probe measured at two hours is 60 spans, of which
32 (`kurji.hearings_per_task`) run per sweep.

## The explicit ask is a door of its own

`POST /kurji/derive` with `{"b3": "…"}` (`slepau/kurji/src/library_ends.rs::derive`)
is a person's ask for the whole recording. It queues the same job the cadence
does — the same queue, the same weighting, one round in flight at most, so it
cannot starve conversions (the ask rides the same derivation slot,
`DB::derive_in_flight`). It is **idempotent**: the durable mark is the
artifact's own version row (`DB::request_full_listen`), so asking twice
leaves the progress standing and queues one more round, never a second full
listen. A record already heard whole answers `{"complete": true}`.

## The measurement that reframed it

**≈0.56 s of wall clock per minute of speech** on a short clip, and **≈0.90 s
per minute end to end** on the long probe (4.77 minutes, 13.7 MB of 24 kHz
mono, one request, 4.27 s including the upload and the 24 kHz → 16 kHz
resample). **A long body is not the problem**: the whole probe went in one
request and came back whole — the span walk exists for the *deadline*, and to
keep a failure from costing an hour.

**The door is the house's own ASR** (decided 2026-10-10): the listen dials
**`tiny-asr`** (`POST /v1/audio/transcriptions`, the row `models.hear` binds)
with `response_format=vtt`. Measured on the same 4.77-minute file: **20.7 s
warm** (4.4 s per audio-minute, 24.0 s cold), answering `vtt`, `verbose_json`,
`srt`, `json` and `text` — but its cues are the model's **28-second windows**
and `verbose_json` carries `duration` and `segments` with **no per-word
timings**. The whisper measurement stays what it is: the comparison, not the
door.

**Only the alignment changes how a cue is read.** Until it lands, a cue from
this door is a window ("Part one: …" four sentences deep), so the row's head
is built from the **text** and never from a cue's span (`hear::judgment_of`
stores `hear::head`), and `around=<mm:ss>` will place its window by
arithmetic rather than by trusting an edge.

## Where the words live — the keys

A derived artifact is a **version** keyed `@<kind>:<of>` off the artifact it
came from (`slepau/kurji/src/db/version.rs::derived`). What a listen lands:

| version key | holds | mime |
|---|---|---|
| `@hear:lanli-hear-v3` | the automatic excerpt's canonical VTT | `text/vtt` |
| `@hear:lanli-hear-v3:full` | the whole recording's canonical VTT | `text/vtt` |
| `@hear-text:lanli-hear-v3` | the excerpt's plain-text projection | `text/plain` |
| `@hear-text:lanli-hear-v3:full` | the whole recording's projection | `text/plain` |
| `@hear:excerpt:lanli-excerpt-v1:<offset>:<secs>` | the listen's input WAV | `audio/wav` |

**The key says which listen it is** (`hear::version_of`): the automatic
excerpt and the whole recording are two artifacts, so a ten-minute excerpt is
never read as a whole recording. And the contract itself has been bumped twice
— `HEAR_VERSION` is `lanli-hear-v3`:

- **v2** was the ten-minute excerpt (v1 heard 60 seconds and landed the plain
  `{text}` reply under a `text/vtt` name with no cues).
- **v3 is the door.** The box's `models.hear` binding moved off a
  whisper.cpp `/inference` machine and onto a `tiny-asr` transcription door —
  and v2's artifacts are whisper's, including the ones it **invented** over
  music (the same line repeated once per cue through an instrumental passage,
  then fabricated lyrics). Words are only worth keeping while the thing that
  heard them is the thing that would hear them now, so every recording is
  re-asked under v3 rather than left with a hallucination standing.

An old key is **not** found under a new one, so the artifact is re-asked rather
than reused (`hear::input_hash` names the same contract, so the judgment cache
re-asks too). The excerpt WAV's key names the **renderer's own recipe**
(`hear::EXCERPT_VERSION`), so changing how an excerpt is rendered re-renders
instead of serving the old bytes.

## A re-hear re-reads the track

The words are the listen's fact, and they are also the **read's whole
input**: the look pass reads a track by handing the small model its
transcript for a caption, tags and a year. That read is keyed by the words it
read (`lanli::look::key_of`, `READ_VERSION` = `lanli-look-sound-v2`), so a
transcript that moves — a new `HEAR_VERSION`, a full listen widening the
excerpt's ten minutes — is a **new question**: the caption the old words
earned is a miss, never an answer.

That is what v1 of the read's key got wrong. It held the content hash and
nothing else, on the reasoning that a look is exact under its hash — true of
a picture, false of a transcript, which belongs to the listen rather than to
the bytes. On 2026-11-02 the v3 re-hear put the real lyrics under "Heard
as" and the sheet kept whisper.cpp's invented line, its caption, its tags
and its year: the read was found at the same key it had always been at, and
`Facts::set_look` refilled them from it on every derive, so no re-hear and no
re-sweep could ever move them.

**"Read as" is never a track's.** `Look::text` is what a *picture* has
written in it; a song's words are what was *heard*, and the row already
carries them (`Facts.heard`, the sheet's "Heard as"). Asked for anything
readable beside the caption, a model echoes the transcript it was handed
straight back into `text` — which is how a hallucinated lyric came to be
drawn under "Read as". `HEARD_PROMPT` asks for `null` there and the read
drops the field whatever the model says (`look::no_readable_text`), so
`Facts.seen_text` stays empty for sound.

**What a member sees after a restart** on a corpus heard and read before
this: the first sweep drops the stale read on sight — the v1 key is not
found, so the old caption, tags, year and "Read as" go rather than being
served — and that same sweep re-hears the track, so "Heard as" is right
again. The sweep after that asks the read with the new words and the
caption, tags and year fill from them. Nothing is ever shown from the old
words in between: a miss is a miss.

## Projections inherit the base's capability constraint

A projection — plain text today, markdown and subtitles owed — is a cheap
version whose key **inherits the base's contract**: `VersionString::derived(kind,
of)` takes `of` from the artifact it projects (`text_key` → `@hear-text:<of>`),
so a projection carries no capability of its own and never parses as a media
version. Nothing serves a key that lies about what it holds.

Projections are **not generated on the read path**: the pass lands the txt
version once, beside the VTT it projects (`pass::land_listen`), so a read
never re-projects megabytes. A build whose input is another artifact already
has its precedent — `Plan::ServeExisting` (`slepau/kurji/src/db/plan.rs`).

## Both shapes download

`GET /kurji/{id}/artifact?key=<version key>` (`slepau/kurji/src/ends.rs::artifact`)
serves any derived version under the record's own id: the row's own
**content type** and a filename carrying the right extension — `.vtt` for a
transcript, `.txt` for its projection. A projection is served by the same
rule as any version; the bytes never change under a key, so the answer is
immutable — and **readable by whoever may read the record**
(`slepau/kurji/src/ends.rs::may_read`, the record door's own rule): a
guest reads the words of a record whose owner published it, a logged-in
member reads any record's, and "not yours" answers as "not there".
(`?key=` itself still asks for a login — a key is an artifact's spelling,
not a record's, so the generic door keeps its older gate; the two names
below are the reader's road.)

**The human road is two names, not a key:** `GET /kurji/{id}/transcript.vtt`
and `GET /kurji/{id}/transcript.txt` answer with the **fullest listen the box
holds** — the whole recording once that listen has landed **whole**, the
automatic excerpt until then. So a reader never picks a key, and there is no
`?full=`: a whole full listen is a superset of the excerpt (same recording,
more of it), so nobody wants the shorter one when both stand, and asking for
more than the box has heard is `POST /kurji/derive`'s job, not a query
param's. **Whole, not merely on record**, because a full listen's row stands
from the moment a person asks (`DB::request_full_listen`) and grows a span at
a time — the door reads `VersionInfo::complete`, so a queued or half-heard
ask never stands in for the recording while the excerpt is what was heard. A
record nobody heard is `404` on both — never a made-up empty transcript. The
`?key=` door stays the **generic** one, the road any derived version is
served from.

Both names answer with `Access-Control-Allow-Origin: *` on both their
shapes, bytes and `404`: the page that asks is sandboxed
(`chunk::ends::PAGE_CSP`), so its fetch is cross-origin and the browser
refuses a response without the header before the gate is ever consulted.
`*` is safe — a cross-origin request carries no cookie, so the visibility
rule above still answers "not there" for anything private. The doors also
**never build**: a transcript is a row the pass landed, and a record nobody
heard is nothing rather than a queued listen.

## Once per (record, capability, box)

Once means **once per (record, capability, box)** — a replica re-derives, as
the vector sidecar does. The key names the **capability and its contract
version, never the vendor**: `models.*`'s row name is a mutable binding and
can be empty, so a changed model must invalidate rather than inherit. The
listen's input hash is `blake3(models::HEAR ‖ version_of(full) ‖ b3)`
(`hear::input_hash`), and `smuni::judgment::key_for`/`in_force` is the rule
every read asks — a swapped `models.hear` finds the words under the same key
and they are not one.

## A delete takes everything

The VTT, the txt projection, the excerpt and the row go with the record:
`ends::remove_media_files` walks **every** version a record carries, keyed
through `VersionReference::path_out`, so a derived artifact is removed
exactly as a thumbnail is — and the excerpt, a version at last, no longer
outlives its record.

## `read` grows a window, and says the model has no ears (owed)

`around=<mm:ss>` is what cue timings buy and a text blob cannot: a window
into the artifact, not just a line or byte slice. And the tool description
should say outright that the model **has no ears** — no chat row carries
`audio>text`, so only words can be handed over and never a file to listen
to. Today `read` (`slepau/tavla/src/tools/read.rs`) slices lines and bytes
and answers a picture, a video or a song with what the household already
knows — no `around`, and the description is silent on ears.

## What is not built

| piece | would touch |
|---|---|
| the button — a viewer that asks for the whole recording (`POST /kurji/derive` with the record's `b3`). The **two downloads are wired** (2026-10-27): the inspector's "Heard as" row carries `GET /kurji/{id}/transcript.vtt` and `.txt` beside the row's bounded head, gated on `look.heard` being non-empty — the artifact and the head land together | `web/apps/kurji/` |
| `around=<mm:ss>` and the "no ears" sentence in `read` | `slepau/tavla/src/tools/read.rs` |
| the `<track>` src — wiring the caption seam to the artifact | `web/apps/kurji/Player.svelte` |
| markdown and srt projections off the same canonical | `pass::land_listen`'s sibling |
| the cue-forced alignment `tiny-asr` is building, which would make a cue a sentence and `around` exact | `slepau/lanli/src/hear.rs` (the parse) |
| video's scene-change captioning (the next payload: one rung per scene, one canonical sheet, one projection — the same span/resume pattern this commit establishes) | the look pass, `plan::sprite_interval` |
| the old `@hear:lanli-hear-v1` artifact's physical removal — it is simply never named again, and the boot sweep reaps it once nothing references it | — |
