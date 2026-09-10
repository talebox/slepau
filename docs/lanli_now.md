# lanli — the librarian today, against its design

> Companion to `docs/lanli.md` (the design settled 2026-09-06, updated
> 2026-09-08 for `docs/kurji.md`'s render layer). That doc says what the
> librarian *should* do and lists the ten seams that get it there. This
> one says what the crate does **today**, seam by seam. Established
> 2026-09-07 by reading `slepau/lanli/src/` and one real ingest of 1,027
> files; **updated 2026-09-08** — seams 2, 3 and 4 landed since, and the
> "card that prompted this" section below is now history, not a live
> defect. Read it for the lesson (a summary line can lie about a batch
> of moves), not as a description of anything the crate still does — the
> whole card apparatus it describes is gone (seam 4). **Updated again,
> same day** — seams 7 and 8 landed: `GET /arrivals` (`arrivals.rs`) and
> the Hamming near-dup rung (`clusters.rs`), plus a small carried finding,
> `POST /guesses`, the bulk sibling of `/about`'s `when_guess` field the
> web needs to band a page of thumbnails at once. **Updated again**
> — `docs/kurji.md`'s own seams 6 (profiles: the device placard's
> rhythm evidence, the person profile, `JUDGE_VERSION` v4) and 7 (watch
> discipline: `SETTLE_SECS` on mtime, churn-last ordering) landed; see
> its seam list, not this doc's numbering, for those two. **Updated
> 2026-09-09** — tier 3 woke (`docs/smuni.md`: the weights ride the
> binary, so every box embeds from first launch), and the crate went
> through the hardening pass in `docs/lanli_smuni_hardening.md`. Neither
> is a seam; both change what the answers below are made of.

## The card that prompted this (historical — the inbox is gone)

> Everything in this section describes `/proposals*`, `Filing.svelte`
> and the DATES pass — retired whole at seam 4, 2026-09-08. No door
> below still exists (`/proposals*` 404s; `filing`'s it-suite is gone
> with it). Kept for the lesson: a card that summarizes a batch by its
> first member can lie about the other 21.

A whole-home ingest of `~/screens` (1,027 screenshots) produced one
card in the filing inbox, back when there was one:

```
1,021 pictures → photos/2025/09          [File them]  [Leave them]
Taken 2025-09.
```

Every number in it is worth reading, because between them they name
three separate things:

**The dates are right.** 1,021 of the 1,027 facts carry
`source: "name"` — the ISO timestamps in the filenames parsed
correctly — and they spread across **22 distinct year-months**, from
`2024-12` to `2026-09`. The remaining 6 are `source: "mtime"`, which
the DATES pass skips on purpose (`proposals.rs`), which is exactly why
the card says 1,021 and not 1,027. The floor did its job.

**The arrow is a lie of summary.** The card is grouped by *batch*, and
its destination comes from one arbitrary member:

```rust
// proposals.rs, proposal_groups
} else if let Some(to) = sure.first().and_then(|p| p.to.rsplit_once('/')).map(|(d, _)| d) {
    g["to"] = json!(to);
}
```

So `→ photos/2025/09` is the first row's folder standing in for 22 of
them, and `Taken 2025-09.` is that row's `why`. Pressing **File them**
approves 1,021 moves into 22 directories while the card names one.
Filing.svelte calls its head "the decision: what, how many, where it
would go… enough to say yes without opening a thing" — and for any
batch that isn't uniform, it isn't.

**They are screenshots, and the floor can't tell.** Of 1,027 facts,
exactly **2** carry the `screenshot` label. The rule
(`rules.rs::screenshot`) matches a name starting with `screenshot` /
`screen shot`, or a `Screenshots` directory ancestor. A folder called
`screens/` full of `2024-12-13T13:44:47-05:00.png` matches neither. So
1,019 screenshots are, to the floor, ordinary photographs — and the
DATES pass never asks anyway:

```rust
let room = match f.kind.as_str() { "image" => "photos", "video" => "videos", _ => continue };
```

Kind alone decides the room. A *correctly* labelled screenshot would
still be proposed into `photos/`.

## Seam status — 6 of 10 landed, 3 superseded before they started

`docs/lanli.md`'s seam list was the plan; `docs/kurji.md` (2026-09-08)
replaced seams 1, 5 and 6 with its own render layer before any of the
three were built, so they never leave "absent" under this doc's own
numbering — read `docs/kurji.md`'s seam list for what actually renders
views today.

| # | seam | status | what is there |
|---|---|---|---|
| 1 | Shelves stand up on what is cached | **superseded** (`docs/kurji.md`) | never built; kurji's views (membership + layout + fence) are the one render layer now |
| 2 | The judgment describes | **built** | `describe_group` (`judge.rs`), `JUDGE_VERSION` v5 (numbered listing rows — parts claim row spans, the reply capped at `REPLY_MAX_TOKENS`; v4's profile and rhythm evidence), v4–v2 answers standing; the root-leave guard retired |
| 3 | Corrections land in place | **built** | `POST /correct` (`told.rs`, `ends.rs`) — a told with structure (`b3s \| group`, `date?`, `label?`, `person?`, `hand?`), the `/when` reader behind it, `DELETE /told/{id}` takes a correction back whole; `POST /resolve` answers kurji's views' meaning filters from the index, no model call |
| 4 | The inbox dies | **built** | `/proposals*`, receipts, the DATES pass, the filing page and the home strip's want-counts are gone; kurji's `lanli:file` cap withdrawn |
| 5 | The sorting table | **superseded** (`docs/kurji.md`) | never built; the view builder's own review surface takes its job |
| 6 | The mount speaks | **superseded** (`docs/kurji.md`) | never built; kurji's mount contract (four doors, the fence's verbs) owns this now |
| 7 | The settle line | **built** | `GET /arrivals` (`arrivals.rs`): a drop, an ingest run, or a chain's day, most recent first, each with `{when, source, files, dated, reading, settled}`; settling is time alone (`SETTLE_SECS`, ≥ the chain gaps so a settled row can never reopen) |
| 8 | Near-dups | **built** | the Hamming rung over `phash` (kurji ask #5) joins the stem/cosine ladder in `clusters.rs`, keyed per owner, with a cosine rung over the built-in embedder's vectors; a component is cut back to one owner-closed group per owner before it leaves, so a fold never crosses people; a cut folds to one row on `date/…` (`db/render.rs`) while every member still answers `/about` and its own `dups/<cluster>/` listing; the look pass borrows the representative's caption for the rest — downhill only, where its owners cover the member's — so a burst costs one look |
| 9 | tavla's tools | **built** | `slepau/tavla/src/tools/`: `find_photos` over `GET /search`, `about.rs` over `/about?b3=`, `views.rs` over kurji's views (and its members door); every one a plain GET with the asker's own cookie, never tavla's service identity |
| 10 | People | **absent** | no `faces`, no `by-person/`; `Told::person` exists in the schema (seam 3) but nothing writes it yet |

Served today: `facets`, `facets/<path>`, `status`, `nudge` (socket);
`/stats`, `/told*`, `/correct`, `/resolve`, `/members`, `/closest`,
`/anchors`, `/colours`, `/marks`, `/vocabulary`, `/devices`,
`/profile*`, `/about`, `/guesses`, `/arrivals`, `/search`, `/when`
(HTTP). `/proposals*` and `/left` are gone — the first 404s, the second
folded into the system shelf's job.

Every one of those is **scoped to the asker**, all the way into the
render: the count on a fold, the caption a near-dup borrows, a facet
headline, `/devices`' rhythm and `/colours`' means, and how far a
person's correction reaches. `GET /stats` and the socket's `status` are
the one deliberate exception — household-wide totals to any logged-in
user, the way kurji's are: how much there is and how far the box has
got, never whose and never what. `docs/lanli.md`, "Shelves", holds the
rule; `docs/lanli_smuni_hardening.md` holds the findings that got it
there.

## What the crate runs on now (2026-09-09)

Not seams — the machinery underneath the answers above:

- **Meaning is derivable and portable.** The floor rules, the near-dup
  ladder, the vector sidecar, the judgment cache and a static embedder
  whose weights ride the binary all live in `smuni/` (`docs/smuni.md`)
  — a library with no door, no state and no network. lanli is its first
  consumer, so the same corpus means the same thing on a phone, a NAS
  and a laptop.
- **Tier 3 is awake with nothing configured.** `pass::embed_pass`
  composes each record's evidence — its name, its folder's words, its
  kind, its labels and events, the folder's placard, the caption, the
  tags, what people told it, what was seen and heard, the head of its
  own bytes — and embeds it with the built-in model. Vectors land in a
  sidecar keyed by the model *and* the recipe, with a blake3 mark per
  record, so an unchanged corpus embeds nothing. The floats are made
  durable before the offsets that name them.
- **Every answer the model gives is cached by its input, never by
  time.** Four prompt contracts (`look`, `hear`, `tier2`, `judge`),
  each with a version in its key and its old versions left standing —
  an answer a person already saw keeps rendering until the fresh one
  lands. A version is never bumped silently; that is the sharpest rule
  in the crate.
- **One bad input can no longer stall a queue.** A door that refuses,
  times out, or answers 200 with something that is not a reply is
  counted against that input, not against the corpus: below the
  threshold the pass backs off, at it the input gets a named cooling
  refusal and the one behind it is served.
- **A pass leaves less behind than it used to.** Offsets, stamps and
  leases are retained against the live key set as a sweep folds, and
  the group memory follows re-keyed groups rather than being orphaned
  under an id nothing derives.

## The design's own refusals, then and now

`docs/lanli.md`, "What lanli is not" — how the retired card broke it,
and where things stand today:

- **Never asks first.** The card was a question card in an inbox, with
  a want-count on the home strip. Gone at seam 4: `/proposals*` 404s,
  there is no strip count, and `describe_group` (seam 2) never asks
  anything — it describes.
- **Never notifies.** Gone the same way: no card, no per-photo loop —
  `GET /arrivals` (seam 7) carries exactly one settled row a person
  reads when they look, never a push.
- **Never invents a date.** Held true then and now — the floor's dates
  come from EXIF, a name, or a person's word; a `POST /correct` (seam
  3) only ever *reads* a date out of a sentence for the caller to
  confirm and PATCH itself. lanli has never applied one.
- **Never writes.** True before seam 3 by absence (there was nothing to
  write with); true after seam 3 by construction — `Told`'s shape has
  no field for a fact kurji owns (kind, arrival), only what a person
  could truthfully say (a date, a label, a name, the words themselves).

Seam 4's gate — *"a whole-home ingest mints zero cards and zero
notifications, and home says one settle line"* — is proven today by
`anchor_blind_filing`'s cells running with zero `/proposals` traffic.

## Where to start (updated 2026-09-08)

What was live and screenshot-shaped when this doc was written is gone
with the inbox; the rule that survived the reshape did land, inside
seam 2's own describing:

- **The screenshot rule is still name-shaped, not fact-shaped**
  (`rules.rs::screenshot`) — a filename prefix or a `Screenshots`
  ancestor, nothing about the bytes. `describe_group`'s `shelf`/`label`
  fields (seam 2) now carry a directory's verdict into kurji's views,
  so a mis-typed screenshot pile still lands as an ordinary photo pile
  there, exactly as it would have in a shelf. Candidate signals,
  cheapest first, unchanged: a name that is *only* a timestamp; a
  `screens`/`screenshots`/`captures` ancestor, case-folded; the image's
  own dimensions matching a known screen size; kurji's probe metadata
  (`Software`, `pixels`).
- **Labels already ride the facet index** (seam 2's `render_labels`),
  so "room chosen by kind alone" is resolved for anything a judgment
  describes; the floor's own `kind` facet still exists for what no
  judgment has reached yet, by design (`docs/lanli.md`'s stance:
  unknown is a shelf, not a question).
- **What's actually next**: seam 10 (people) is the only one left
  unbuilt under this doc's own numbering; 1, 5 and 6 are
  `docs/kurji.md`'s to build now. Off the seam list, the named open
  work is the sidecar's compaction (`docs/lanli.md`, open questions),
  the image half of tier 3, and search learning meaning — the semantic
  term needs a real library before its weight can be honest.

Nothing here needs a fed lane. `rules.rs`, grouping and the facet index
are pure; `tests/it/lanli.rs` gates the door.
