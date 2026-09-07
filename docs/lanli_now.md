# lanli — the librarian today, against its design

> Companion to `docs/lanli.md` (the design settled 2026-09-06). That
> doc says what the librarian *should* do and lists the ten seams that
> get it there. This one says what the crate does **today**, seam by
> seam, and separates the defects that die with the reshape from the
> ones that survive it. Established 2026-09-07 by reading
> `slepau/lanli/src/` and one real ingest of 1,027 files, not by
> reading the plan.

## The card that prompted this

A whole-home ingest of `~/screens` (1,027 screenshots) produced one
card in the filing inbox:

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

## Seam status — 0 of 10 started

`docs/lanli.md`'s seam list is the plan; none of it has landed. What
exists is the design the 2026-09-06 revision was written to replace.

| # | seam | status | what is there instead |
|---|---|---|---|
| 1 | Shelves stand up on what is cached | **absent** | no `shelves.rs`; `facets/date` and `facets/kind` only. `tucked` exists as a verdict→path fragment in `pass.rs`, rendered nowhere; no `system/`, no `around-<era>/`, no `arrivals/` |
| 2 | The judgment describes | **absent** | `judge_group` with verdicts (`judge.rs`); no `describe_group` |
| 3 | Corrections land in place | **absent** | no `POST /correct`; `told` and `/when` carry the weight |
| 4 | The inbox dies | **absent** | the whole card machinery is live — `/proposals*`, receipts, the DATES pass, the filing page, the home strip's want-counts. This is the card above |
| 5 | The sorting table | **absent** | no `GET /table` |
| 6 | The mount speaks | **absent** | no verb matrix, no `.librarian`, no status file |
| 7 | The settle line | **absent** | no `GET /arrivals` |
| 8 | Near-dups | **absent** | no `phash` anywhere (media ask #5 unlanded) |
| 9 | tavla's tools | **absent** | — |
| 10 | People | **absent** | no `faces`, no `by-person/` |

Served today: `facets`, `facets/date/**`, `facets/kind/**`, `status`,
`nudge` (socket); `/stats`, `/proposals*`, `/told*`, `/about`,
`/search`, `/when`, `/left` (HTTP).

## The design's own refusals, as the card breaks them

`docs/lanli.md`, "What lanli is not":

- **Never asks first.** *"No question cards, no inbox, no badge, no
  count of wants anywhere."* The card is a question card in an inbox,
  with a want-count on the home strip.
- **Never notifies.** *"At most one settle line per arrival, then
  silence."* An ingest produces a card, a strip line and (until
  2026-09-07) a per-photo notification loop.
- **Never invents a date.** Kept — the dates came from names, and the
  6 mtime-dated files were skipped rather than guessed at. The floor
  is honest; only its summary isn't.

Seam 4's gate is written for precisely this ingest: *"a whole-home
ingest mints zero cards and zero notifications, and home says one
settle line."* Today it mints one card standing for 1,021 moves.

## Which defects survive the reshape

The distinction that matters, because most of what is wrong above is
scheduled for deletion and should not be repaired.

**Dies with seam 4 — do not fix:**

- the card's one-destination summary (`sure.first()`). Real, and a
  consent defect while the inbox lives, but the inbox is retired
  whole. Worth a one-line honest fallback (`→ 22 places`) only if the
  inbox is going to stand for another month.
- receipts, trust counters, the want-count, the DATES pass itself.

**Survives — the floor, which everything above only sharpens:**

- **The screenshot rule is name-shaped, not fact-shaped.**
  `rules.rs::screenshot` is a filename prefix and one directory name.
  Every screenshot tool that writes a timestamp — and every folder not
  called `Screenshots` — is invisible to it. Seam 1 renders `system/`
  from the same signal, so 1,019 screenshots land wrong in *shelves*
  too, exactly as they land wrong in cards today. This is the cheapest
  high-value fix in the crate and it is owed before seam 1, not after.
  Candidate signals, cheapest first: a name that is *only* a
  timestamp; a `screens`/`screenshots`/`captures` ancestor, case-
  folded; the PNG's own dimensions matching a known screen size;
  media's probe metadata (`Software`, `pixels`).
- **Room is chosen by `kind` alone.** Labels exist and are computed;
  nothing downstream consults them. Under shelves the same shortcut
  becomes "every image is a photograph", which is the claim the
  `system/` shelf exists to deny.

## Where to start

1. **Widen the screenshot rule** (floor, survives, ~an afternoon,
   unit-testable in-crate — `rules.rs` is pure).
2. **Let labels pick the room**, not `kind` — under cards now, under
   shelves later.
3. **Seam 1**, which makes the card above disappear for the right
   reason: the screenshots render under `system/`, no question asked,
   and search still finds every one of them.

Nothing here needs a fed lane. `rules.rs`, grouping and the shelf
render are pure; `tests/it/lanli.rs` gates the door.
