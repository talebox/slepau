# faces — people in the library

> **Status: design, 2026-09-05; revised 2026-09-06 for the shelf design.
> Nothing built (swept 2026-09-26 at `c79826f0`).** Companion to
> `docs/lanli.md` §People; the kurji half is kurji ask #6 there. The
> revision: **the cluster card never ships** — naming is pull-only, like
> everything the librarian does now. Off by default, optional forever: a box
> without the sidecar has no face clusters and no crop door, and nothing
> else changes.

**kurji states facts about bytes; lanli derives meaning from facts.** A face's box and
its embedding are facts about pixels: kurji's. Which faces are one person, and who that
person is, is meaning: lanli's, where **no model ever guesses a face — person is
told-only, pull-only** — and no LLM is anywhere in identity.

## Refusals

- **Never names a person the household didn't.** A name comes from a person's
  word (`told`), never from a model, never from a filename.
- **No model verifies identity.** A multimodal model describes a face ("an
  elderly woman, smiling"); it cannot say two faces are one person. The LLM's
  only role is the one it already has: the reader turns "that's grandma Rosa
  and uncle Pete on the left" into names.
- **Embeddings never leave the box** — derived, so the pool never replicates
  them (`docs/talebox_plan.md`); the biometric vectors stay where the bytes
  are. Names are `told` and seal with the savefile.
- **A face can be forgotten.** "Forget this face" is a told-level suppression:
  the cluster leaves the shelves and the group listing, while the photos stay
  searchable by everything else — lanli never hides.
- **Off by default**, on when the sidecar is present *and* the household turns
  it on (`FACES = on`); a household that never wants it never has a vector on
  disk.
- **Never asks.** No name card, no merge card, no "who is this?". An unnamed
  cluster is a shelf (`by-person/_unknown/<n>/`), named at the point of
  encounter — whenever, or never, and never is fine.

## The pipeline — deterministic end to end

```
kurji   detect → 5 landmarks → align (112×112 chip) → embed (512-d, L2) → facts.faces
lanli   cluster (cosine, incremental) → people (told names) → by-person/, the sorting table
```

Every step is cached by content hash and `FACE_MODEL` version, like a look: computed once, invalidated by its input changing, never by time.

### kurji's half — the sidecar and the probe

A long-lived sidecar (ours, in the workspace: Rust, ONNX models fetched as blobs) that kurji finds on the `PATH` at boot exactly as it finds `pdftoppm`, and speaks to over JSONL — not one exec per file, since model load dominates; absent → the feature is absent.

The probe carries `faces: Vec<Face>`, versioned by `FACE_MODEL`: `bbox` in display-space, five `landmarks`, a `quality` (detector score × relative size — small, blurred and profile faces score low and are kept, not clustered), and a 512-d L2-normalized `vec` of f16. Detection runs on the **full-resolution** raster, not the 800px thumb: a face in a group photo on the thumb is ~40 px, too small to embed. The aligned chip is read **in process**: the mind that clusters is kurji's own task (`slepau/kurji/src/derive/`), so it reads the record's bytes the way the pass does and hands them to the library — never a `b3`, never a fetch. (The `GET {kurji}/librarian/face/{b3}/{n}` door this design once named existed only so a separate mind process could fetch its own input; with the mind in process it is not reopened.)

### lanli's half — clusters and names

- **Clustering is incremental and deterministic.** A new face joins the
  nearest cluster whose centroid is within `FACE_CLUSTER_COS` (~0.55; a wrong
  merge costs a person a correction, a missed one a rename), else it starts
  one; faces below `FACE_MIN_QUALITY` count as "someone" and stay out of
  clusters. Clusters are **derived** — recomputable from `facts.faces` — so
  they are never sealed.
- **Names are `told`.** `people: PersonId → {name, by, when, forgotten?}`; a
  cluster carries a `PersonId` or nothing. After a `FACE_MODEL` bump every
  cluster is rebuilt and each named person re-attaches to the cluster nearest
  their old centroid; if none is close, the clusters surface unnamed on the
  sorting table like any others — nothing asks.
- **Children drift.** A child's face across ten years splits into clusters by
  age; saying "that's Rosa too" — or renaming the cluster onto
  `by-person/rosa` — is how they rejoin.

## Naming — pull-only, three verbs

The cluster card never ships: "these 40 faces look like one person — who?" is the same question whether it wears a card or a badge, and the librarian never asks. Prepared ground replaces it — **`by-person/`** (named people and `_unknown/<n>/` sorted by size, so `mv by-person/_unknown_3 by-person/rosa` names forty faces in one rename; dacru's mount ask, `docs/lanli.md`), **the shelf head's one field** in the island, and **the sorting table** of the biggest unnamed clusters, five chips each through the chip read in process.

Names go through the reader like any other told: "Rosa" said about a photo with three faces and two known clusters names the third by exclusion, and two clusters told the same name share one `PersonId`.

## What it gives the librarian

- **Names instead of a count** in the group listing: `people: Rosa, Pete, +1
  unknown` is far stronger evidence than `people: 3`.
- **`by-person/`** — `<name>/` and `_unknown/<n>/` sorted by cluster size,
  derived, read-mostly, regenerable, like every shelf.
- **Search** — a person's name hits every photo they are in, at told
  confidence.

## Models — pick by license first

Size and RAM are not the constraint (the feature is optional and loads only where it can). **Weight licensing is**: every face dataset's provenance is murky (MS1M was retracted), so pick weights whose license is clean.

| step | candidate | size | license |
|---|---|---|---|
| detect | YuNet (OpenCV Zoo) | ~0.3 MB | Apache-2.0 — 5 landmarks, fast, the clean default |
| detect | SCRFD-2.5g (InsightFace) | ~3 MB | **weights non-commercial** (code MIT) — best accuracy/speed |
| embed | GhostFaceNet | ~16 MB | MIT (verify the weights) — within ~1% of the r50 reference |
| embed | SFace (OpenCV Zoo) | ~37 MB | Apache-2.0 — pairs with YuNet, ok on hard sets |
| embed | ArcFace iResNet50 (`buffalo_l`) | ~170 MB | **weights non-commercial** — the reference quality |
| embed | MobileFaceNet | ~4 MB | varies by port — fastest, noticeably weaker |

**Pick:** YuNet + GhostFaceNet if GhostFaceNet's weights check out, YuNet + SFace otherwise; both fit in `FACE_MODEL` as a version string, so a later swap is a re-derive, not a migration. Unverified: EdgeFace's and AdaFace's weight terms.

## Seams

Each pays alone, gated in-crate and by `slepau/talebox/tests/it/lanli.rs` against a real kurji with a stub sidecar (fixed vectors for fixed fixtures — the model is not under test, the plumbing is):

1. **The sidecar** — YuNet + the chosen embedder over JSONL, models as lazily
   fetched blobs, `FACE_MODEL` in every reply. Gate: a fixture photo yields
   the expected count, boxes and a stable vector across runs.
2. **`faces` on the probe** (kurji ask #6) — found on the `PATH` at boot,
   called after the probe on rasters and posters, recorded once, healed on
   `FACE_MODEL` change like a contradicted probe; the chip read in process. Gate: a photo
   probed twice calls the sidecar once; removing the sidecar adds no faces.
3. **Clusters and `people`** — the incremental pass, `people` sealed,
   `by-person/` served over the socket, `people` names in the group listing.
   Gate: forty stub faces of one person are one cluster; drop the savefile,
   re-sweep, same clusters; the name survives.
4. **Naming** — the three verbs, `person` words through the reader, exclusion
   by known clusters, merge by same name, forget. Gate: "that's Rosa" names
   the cluster via either verb and `by-person/Rosa/` lists the photos; "forget
   this face" empties it and `/about` still finds every photo; nothing
   anywhere asks.
5. **The model bump** — `FACE_MODEL` changes, every cluster rebuilds, named
   people re-attach by nearest centroid. Gate: no name lost; a drifted
   person's clusters sit unnamed on the sorting table, zero questions minted.

## Open questions

- **Thresholds** — `FACE_CLUSTER_COS` and `FACE_MIN_QUALITY` are
  model-specific; settle them on the golden set once the embedder is picked.
- **Video** — the poster frame only, today; faces across a video's frames is a
  different budget.
- **Whose faces** — a face is in a photo the photo's owner holds, and the
  person in it may be another household member: names are scoped to who told
  them, and whether a name shows in another member's `by-person/` is the
  household's call, off until asked.
- **Sync** — clusters are derived and stay home; whether `people` (names)
  travel with `told` to a second box is the question the wire's chapter
  answers for every told row.
