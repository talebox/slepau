# faces — people in the library

> **Status: design, 2026-09-05; revised 2026-09-06 for the shelf design.
> Nothing built (swept 2026-09-26 at `c79826f0`).** Companion to
> `docs/lanli.md` §People; the kurji half is kurji ask #6 there. The
> revision: **the cluster card never ships** — naming is pull-only, like
> everything the librarian does now. Off by default, optional forever: a box
> without the sidecar has no face clusters and no crop door, and nothing
> else changes.

Every photo library wants "photos of grandma", and it is the one
derivation people are right to be careful about. So it gets a document
of its own, with the refusals first, and it lives on the same founding
line as everything lanli does:

> **kurji states facts about bytes; lanli derives meaning from facts.**

A face's box and its embedding are facts about pixels: kurji has the
bytes at full resolution and already picks optional tools off the
`PATH` at boot, so detection and embedding are kurji's. Which faces are
one person, and who that person is, is meaning: lanli's. No LLM is
anywhere in identity.

## Refusals

- **Never names a person the household didn't.** A name comes from a
  person's word (`told`), never from a model, never from a filename.
- **No model verifies identity.** A multimodal model describes a face
  ("an elderly woman, smiling"); it cannot say two faces are one person
  and scores below twenty-year-old methods when asked to. The LLM's
  only role is the one it already has: the reader turns "that's grandma
  Rosa and uncle Pete on the left" into names.
- **Embeddings never leave the box.** They are derived, so the pool
  never replicates them (`talebox_plan.md`, relaxed policy) — but say
  it: biometric vectors stay where the bytes are. Names are `told` and
  seal with the savefile like every other word a person said.
- **A face can be forgotten.** "Forget this face" is a told-level
  suppression: the cluster leaves the shelves and stays out of the
  group listing. The photos stay searchable by everything else —
  lanli never hides.
- **Off by default.** On when the sidecar is present *and* the
  household turns it on (`FACES = on`). A household that never wants
  it never has a vector on disk.
- **Never asks.** The librarian's never-asks refusal holds here harder
  than anywhere: no name card, no merge card, no "who is this?".
  An unnamed cluster is a shelf (`by-person/_unknown/<n>/`), named at
  the point of encounter — whenever, or never, and never is fine.

## The pipeline — deterministic end to end

```
kurji   detect → 5 landmarks → align (similarity transform → 112×112 chip)
        → embed (512-d, L2-normalized) → facts.faces
lanli   cluster (cosine, incremental) → people (told names) → by-person/,
        the sorting table
```

Every step is cached by content hash and `FACE_MODEL` version, like a
look: computed once, invalidated by its input changing, never by time.

### kurji's half — the sidecar and the probe

A long-lived sidecar process (ours, in the workspace: Rust, ONNX models
fetched as blobs and loaded lazily) that kurji finds on the `PATH` at
boot exactly as it finds `pdftoppm`, and speaks to over stdin/stdout
JSONL or a local socket — not one exec per file, since model load
dominates. Absent → the feature is absent.

On the probe, per image (and per video poster):

```rust
faces: Vec<Face>          // versioned by FACE_MODEL; empty when none
struct Face {
    bbox: [f32; 4],       // display-space, normalized
    landmarks: [[f32; 2]; 5],
    quality: f32,         // detector score × relative size; small, blurred,
                          // profile faces score low and are kept, not clustered
    vec: Vec<f16>,        // 512-d, L2-normalized
}
```

Faces are detected on the **full-resolution** raster, not the 800px
thumb: a face in a group photo on the thumb is ~40 px, too small to
embed. This is the strongest reason the work is kurji's.

A **crop door**, `GET {kurji}/librarian/face/{b3}/{n}`, renders the
aligned chip so a shelf head or the sorting table can show one — lanli
still never holds a byte.

### lanli's half — clusters and names

- **Clustering is incremental and deterministic.** A new face joins the
  nearest cluster whose centroid is within `FACE_CLUSTER_COS` (~0.55 for
  ArcFace-family embeddings; tighter than verification's ~0.35–0.4,
  because a wrong merge costs a person a correction and a missed merge
  costs one more rename), else it starts one. Faces below
  `FACE_MIN_QUALITY` count as "someone" in the listing and stay out of
  clusters. Brute-force cosine over ~225k vectors is ~10 ms; no ANN
  index. Clusters are **derived** — recomputable from `facts.faces` —
  so they are never sealed.
- **Names are `told`.** `people: PersonId → {name, by, when,
  forgotten?}`; a cluster carries a `PersonId` or nothing. The
  assignment survives re-clustering by centroid: after a `FACE_MODEL`
  bump every cluster is rebuilt and each named person re-attaches to
  the cluster nearest their old centroid; if none is close, the
  clusters surface unnamed on the sorting table like any others —
  nothing asks.
- **Children drift.** A child's face across ten years splits into
  clusters by age. That is expected; saying "that's Rosa too" — or
  renaming the cluster onto `by-person/rosa` — is how they rejoin,
  and a named person may own several clusters.

## Naming — pull-only, three verbs

The cluster card is the one piece of the 2026-09-05 design that never
ships: "these 40 faces look like one person — who?" is the same
question whether it wears a card or a badge, and the librarian never
asks. What replaces it is prepared ground:

- **`by-person/`** renders named people and `_unknown/<n>/` clusters
  sorted by size, so the biggest unnamed cluster is the obvious one —
  in the mount, naming it is `mv by-person/_unknown_3 by-person/rosa`:
  forty faces named in one rename (dacru's mount ask — `docs/lanli.md`).
- **The shelf head's one field** in the island: a name typed where the
  cluster is being looked at.
- **The sorting table** lists the biggest unnamed clusters, each with
  five chips through the crop door and the one field — for the rainy
  day, one tap or one name each.

Names go through the reader like any other told. "Rosa" said about a
photo with three faces and two known clusters names the third by
exclusion; with two unknown, the field's follow-up shows chips and asks
nothing on its own — the person opened the conversation. "That's Rosa
and Pete on the left" is two names and a position — the reader gets the
names, the left/right resolves against what is already known or waits.
A merge is the same word twice: two clusters told the same name share
one `PersonId`.

## What it gives the librarian

- **Names instead of a count in the group listing.** `people: Rosa,
  Pete, +1 unknown` is far stronger evidence than `people: 3`: "photos
  of people in a left `tmp/`" becomes "photos of your family in
  `tmp/`" on `worth-a-look/`, and a group's `label` can carry names.
- **`by-person/`** — `<name>/` and `_unknown/<n>/` sorted by cluster
  size, so the biggest unnamed cluster is the obvious one to name.
  Derived, read-mostly, regenerable, like every shelf.
- **Search** — a person's name hits every photo they are in, at told
  confidence.

## Models — pick by license first

Size and RAM are not the constraint (the feature is optional and loads
only where it can). **Weight licensing is.** Every face dataset's
provenance is murky (MS1M was retracted), so pick weights whose license
is clean and say so.

| step | candidate | size | license | note |
|---|---|---|---|---|
| detect | YuNet (OpenCV Zoo) | ~0.3 MB | Apache-2.0 | 5 landmarks, fast; the clean default |
| detect | SCRFD-2.5g (InsightFace) | ~3 MB | **weights non-commercial** | best accuracy/speed; code MIT, weights are not |
| embed | GhostFaceNet | ~16 MB | MIT (verify the weights) | within ~1% of the r50 reference |
| embed | SFace (OpenCV Zoo) | ~37 MB | Apache-2.0 | pairs with YuNet; ok, not great on hard sets |
| embed | ArcFace iResNet50 (`buffalo_l`) | ~170 MB | **weights non-commercial** | the reference quality |
| embed | MobileFaceNet | ~4 MB | varies by port | fastest; noticeably weaker on hard cases |

Unverified as of this writing: EdgeFace and AdaFace weight terms — check
before choosing. dlib's 128-d model is public domain but drags C++ dlib
in; not worth it.

**Pick:** YuNet + GhostFaceNet if GhostFaceNet's weights check out;
YuNet + SFace otherwise. Both fit in `FACE_MODEL` as a version string
so a later swap is a re-derive, not a migration.

### Runtime

Two Rust routes:

- **`ort`** (ONNX Runtime bindings): fastest, CPU by default, optional
  CUDA / ROCm / CoreML execution providers. Links a ~20–30 MB C++
  library; cross-compiling for ARM is the annoying part — one more
  reason it is a sidecar and not in the one binary.
- **`tract`** (pure Rust): no C deps, cross-compiles anywhere, ~2–4×
  slower on CPU. For models this small that is fine.

The sidecar owns the choice; kurji only sees JSONL. Start with `ort`
on x86, `tract` where `ort` won't build.

### Cost — order of magnitude, household x86 CPU

| step | model | CPU per image | any GPU |
|---|---|---|---|
| detect at 640 px | YuNet / SCRFD-2.5g | 10–30 ms | ~3 ms |
| embed, per face | GhostFaceNet / MobileFaceNet | 5–15 ms | ~1 ms |
| embed, per face | iResNet50 | 40–80 ms | ~2 ms |

~5–10 photos/s CPU with the big embedder, 2–3× that with the small one,
50–100/s on a GPU. The plausible library (~150k pictures, ~1.5 faces
each) is hours to a day in the background, once. RAM: models plus
runtime under 500 MB. Vectors: 512 × f16 = 1 KB a face, ~250 MB total,
in lanli's mmap'd `vectors` file. A Pi does 1–2 photos/s with the small
models — works, slowly, or stays off.

The face pipeline's parked criterion (≥10 images/s on a household CPU,
≤500 MB, sidecar only) is met by YuNet + GhostFaceNet; r50 is borderline
on speed. When a box serves image embeddings for search, this sidecar's
runtime is the natural place for them to land.

## Seams

Each pays alone, gated in-crate and by `slepau/talebox/tests/it/lanli.rs`
against a real kurji with a stub sidecar (fixed vectors for fixed fixtures —
the model is not under test, the plumbing is):

1. **The sidecar.** A workspace binary: YuNet + the chosen embedder
   over JSONL, models as lazily fetched blobs, `FACE_MODEL` in every
   reply. Gate: a fixture photo yields the expected count, boxes and a
   stable vector across runs.
2. **`faces` on the probe** (kurji ask #6). Found on the `PATH` at
   boot, called after the probe on rasters and posters, recorded once,
   healed on `FACE_MODEL` change like a contradicted probe; the crop
   door. Gate: a photo probed twice does not call the sidecar twice;
   removing the sidecar leaves old `faces` in place and adds none.
3. **Clusters and `people`.** The incremental pass in lanli, `people`
   sealed, `by-person/` served over the socket, `people` names in the
   group listing. Gate: forty stub faces of one person are one
   cluster; drop the savefile, re-sweep, same clusters; the name
   survives.
4. **Naming.** The three verbs — the rename in the mount, the shelf
   head's field, the sorting table entry — `person` words through the
   reader, exclusion by known clusters, merge by same name, forget.
   Gate: "that's Rosa" names the cluster via either verb and
   `by-person/Rosa/` lists the photos; "forget this face" empties it
   and `/about` still finds every photo; nothing anywhere asks.
5. **The model bump.** `FACE_MODEL` changes; every cluster rebuilds;
   named people re-attach by nearest centroid. Gate: no name lost;
   a drifted person's clusters sit unnamed on the sorting table,
   zero questions minted.

## Open questions

- **Thresholds** — `FACE_CLUSTER_COS` and `FACE_MIN_QUALITY` are
  model-specific; settle them on the golden set once the embedder is
  picked, not in the doc. (The merge band died with the merge card —
  a borderline pair is two clusters until someone names them once each.)
- **Video** — the poster frame only, today. Faces across a video's
  frames is a different budget.
- **Whose faces** — a face is in a photo the photo's owner holds; the
  person in it may be another household member. Names are scoped to
  who told them; whether a name told by one member shows in another's
  `by-person/` is the household's call and stays off until asked.
- **Sync** — clusters are derived and stay home; whether `people`
  (names) travel with `told` to a second box is the same question the
  wire's chapter answers for every told row.
