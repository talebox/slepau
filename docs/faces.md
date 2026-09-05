# faces — people in the library

> **Status: design, 2026-09-05. Nothing built.** Companion to
> `docs/lanli.md` §People; the media half is media ask #6 there. Off by
> default, optional forever: a box without the sidecar has no
> `by-person/` and nothing else changes.

Every photo library wants "photos of grandma", and it is the one
derivation people are right to be careful about. So it gets a document
of its own, with the refusals first, and it lives on the same founding
line as everything lanli does:

> **media states facts about bytes; lanli derives meaning from facts.**

A face's box and its embedding are facts about pixels: media has the
bytes at full resolution and already picks optional tools off the
`PATH` at boot, so detection and embedding are media's. Which faces are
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
  suppression: the cluster leaves cards and facets and stays out of
  the group listing. The photos stay searchable by everything else —
  lanli never hides.
- **Off by default.** On when the sidecar is present *and* the
  household turns it on (`FACES = on`). A household that never wants
  it never has a vector on disk.
- **One card per cluster, never per photo.** The librarian's rule about
  questions holds here harder than anywhere.

## The pipeline — deterministic end to end

```
media   detect → 5 landmarks → align (similarity transform → 112×112 chip)
        → embed (512-d, L2-normalized) → facts.faces
lanli   cluster (cosine, incremental) → people (told names) → cards, by-person/
```

Every step is cached by content hash and `FACE_MODEL` version, like a
look: computed once, invalidated by its input changing, never by time.

### media's half — the sidecar and the probe

A long-lived sidecar process (ours, in the workspace: Rust, ONNX models
fetched as blobs and loaded lazily) that media finds on the `PATH` at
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
embed. This is the strongest reason the work is media's.

A **crop door**, `GET {media}/librarian/face/{b3}/{n}`, renders the
aligned chip so a card can show one — lanli still never holds a byte.

### lanli's half — clusters and names

- **Clustering is incremental and deterministic.** A new face joins the
  nearest cluster whose centroid is within `FACE_CLUSTER_COS` (~0.55 for
  ArcFace-family embeddings; tighter than verification's ~0.35–0.4,
  because a wrong merge costs a person a correction and a missed merge
  costs one yes/no card), else it starts one. Faces below
  `FACE_MIN_QUALITY` count as "someone" in the listing and stay out of
  clusters. Brute-force cosine over ~225k vectors is ~10 ms; no ANN
  index. Clusters are **derived** — recomputable from `facts.faces` —
  so they are never sealed.
- **Names are `told`.** `people: PersonId → {name, by, when,
  forgotten?}`; a cluster carries a `PersonId` or nothing. The
  assignment survives re-clustering by centroid: after a `FACE_MODEL`
  bump every cluster is rebuilt and each named person re-attaches to
  the cluster nearest their old centroid, or asks once if none is
  close.
- **Children drift.** A child's face across ten years splits into
  clusters by age. That is expected; the merge card is how they rejoin,
  and a named person may own several clusters.

## Cards

Two shapes, both the librarian's one card:

- **"These 40 faces look like one person — who?"** One per unnamed
  cluster, largest first, with five chips through the crop door and a
  `person` answer type. Only clusters above `FACE_CARD_MIN` faces get a
  card; the long tail stays under `by-person/_unknown/` for anyone who
  wants to name it.
- **"Are these the same person?"** A yes/no card for two clusters whose
  centroids sit in the band between merge and keep-apart (children,
  glasses, twenty years). Yes merges under one `PersonId`; no is
  remembered so it is never asked again.

Answers go through the reader like any other. "Rosa" said about a photo
with three faces and two known clusters names the third by exclusion;
with two unknown it asks "which one?" with chips. "That's Rosa and Pete
on the left" is two names and a position — the reader gets the names,
the left/right goes to a follow-up if it can't be resolved by what is
already known.

## What it gives the librarian

- **Names instead of a count in the group listing.** `people: Rosa,
  Pete, +1 unknown` is far stronger evidence than `people: 3`: "photos
  of people in a left `tmp/`" becomes "photos of your family in
  `tmp/`" for a flag, and `file` labels can carry names.
- **`by-person/`** — `<name>/` and `_unknown/<n>/` sorted by cluster
  size, so the biggest unnamed cluster is the obvious one to name.
  Derived, read-only, regenerable, like every facet.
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

The sidecar owns the choice; media only sees JSONL. Start with `ort`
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

The parked tier-3 criterion (≥10 images/s on a household CPU, ≤500 MB,
sidecar only) is met by YuNet + GhostFaceNet; r50 is borderline on
speed. When a box serves image embeddings for search, this sidecar's
runtime is the natural place for them to land.

## Seams

Each pays alone, gated in-crate and by `tests/it/lanli.rs` against a
real media with a stub sidecar (fixed vectors for fixed fixtures — the
model is not under test, the plumbing is):

1. **The sidecar.** A workspace binary: YuNet + the chosen embedder
   over JSONL, models as lazily fetched blobs, `FACE_MODEL` in every
   reply. Gate: a fixture photo yields the expected count, boxes and a
   stable vector across runs.
2. **`faces` on the probe** (media ask #6). Found on the `PATH` at
   boot, called after the probe on rasters and posters, recorded once,
   healed on `FACE_MODEL` change like a contradicted probe; the crop
   door. Gate: a photo probed twice does not call the sidecar twice;
   removing the sidecar leaves old `faces` in place and adds none.
3. **Clusters and `people`.** The incremental pass in lanli, `people`
   sealed, `by-person/` served over the socket, `people` names in the
   group listing. Gate: forty stub faces of one person are one
   cluster; drop the savefile, re-sweep, same clusters; the name
   survives.
4. **Cards.** The name card and the merge card, `person` answers
   through the reader, exclusion by known clusters, forget. Gate:
   "that's Rosa" names the cluster and `by-person/Rosa/` lists the
   photos; "forget this face" empties it and `/about` still finds
   every photo; a `no` on a merge is never asked again.
5. **The model bump.** `FACE_MODEL` changes; every cluster rebuilds;
   named people re-attach by nearest centroid. Gate: no name lost, at
   most one card per person that drifted.

## Open questions

- **Thresholds** — `FACE_CLUSTER_COS`, the merge band, `FACE_MIN_QUALITY`
  are model-specific; settle them on the golden set once the embedder
  is picked, not in the doc.
- **Video** — the poster frame only, today. Faces across a video's
  frames is a different budget.
- **Whose faces** — a face is in a photo the photo's owner holds; the
  person in it may be another household member. Names are scoped to
  who told them; whether a name told by one member shows in another's
  `by-person/` is the household's call and stays off until asked.
- **Sync** — clusters are derived and stay home; whether `people`
  (names) travel with `told` to a second box is the same question the
  wire's chapter answers for every told row.
