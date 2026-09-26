# Best practices — the rules the work follows

> **Status: standing rules, written 2026-09-11, in force now.** This doc
> owns **how** work is done here; `docs/family.md`, `docs/replication.md`
> and each area's ledger own **what** is built. Where a plan's method and
> this doc disagree, this doc wins or the plan amends it out loud.
> `AGENTS.md` is the agent-facing index; §1 is the detail behind its
> Validation section.

> **A rule with no gate is a wish.** Every rule below names the command,
> the test, the type or the owner-and-date that holds it. A rule that
> can't be gated isn't a rule — it's a hope, and hopes rot.

The shape behind the gates: **green is a command, not a memory.** The
list is short enough to run at every seam, and nothing runs it for you.

---

## 1. Green is a command

Run the cheapest gate that can catch your change; widen only when it
can't. Most edits stop at the first two rows.

| gate | catches | when |
|---|---|---|
| `agent fmt` | formatting drift (the nightly `rustfmt.toml`) | always |
| `agent check --warnings` | type errors **and** warnings | always |
| `agent test <crate>` | the crate's own tests | the crate you touched |
| `agent guards` | raw `.read()/.write()/.lock().unwrap()` sites (`scripts/gates/guard_scan.py`); a conflict marker left in a tracked file (`scripts/gates/conflict_scan.py`) | any lock work; every merge |
| `agent nginx` | routing table vs rendered config | `config/routes.toml`, nginx parts |
| `agent atlas check` | `docs/ui/atlas.md` vs a fresh render of routes, stores and links | routes, stores or links changed |
| `test matrix` | the engine's floors, in-process (~11 s) | wire, placement, fold work |
| `agent test` (workspace) | everything in-tree (~1.5 min) | before a seam lands |
| `test fed` / `test e2e` / `test app` | the real lanes, many minutes | only at their seam (federation, full stack, the shell) |

- **A wave ends green**, with its docs' status lines flipped and
  `promises.toml` reconciled in the same commits.
- **No CI, on purpose** (`docs/ram.md`, T3): `master` tracks `rad`, so a
  workflow vendored for another forge is dead config with a YAML
  extension. The consequence is ours to carry — these gates are local
  commands, and a **pre-push hook** chaining them is the standing
  recommendation. It is what "every gate runs on every push" actually
  means here.
- **A warning is not noise.** `agent check --warnings` on a clean tree
  shows cargo's own transcript and `check OK`, nothing else; plain
  `agent check` hides warnings, which is exactly why the rule exists. A
  finished migration's leftovers — unused imports, orphaned helpers — are
  the classic residue: delete them in the commit that finishes the
  migration. Fix a warning or `#[allow]` it with the reason on the line
  above; never `#[allow]` bare.
- **A merge is done when no marker rode it.** `agent guards` reads every
  tracked text file (`git ls-files`, so other worktrees and build trees are
  not read) and fails on the lines git writes into a conflicted merge, as
  `file:line: what` and a count. A bare `=======` is flagged only beside
  one of them: it is a markdown setext heading underline too, and this
  tree's docs are full of `=` rules. The night of 2026-09-21 merged eight
  branches and a `<<<<<<< HEAD` line in `docs/ui/audit_apps.md`
  (`ac4fd066`) rode through every lane; the line left in `3c05b07c`. The
  lane's edges are pinned by `scripts/gates/test_conflict_scan.py`.

## 2. One spelling per seam

A seam has exactly one spelling. A migration lands whole, or it lands
with a burn-down: the old spelling dies in the same cut, or the residue
is listed with an owner and a count that only falls.

- **Half-migrated is the expensive state** — every reader has to ask
  which shape this file uses. The live burn-downs are named in
  `docs/ram.md` (N1's plane global, W1's socket dispatch, E1's string
  boundaries); new work must not add to any of them.
- **A new socket surface is a `common::resources!` table**, never a
  hand-rolled `split('/')` + `pop_front()` walker. The table and the
  browser's generated copy (`web/common/stores/resources/*.ts`, checked
  by `socket::table::the_browsers_copy_is_fresh`) are one edit.
- **A count is a proxy, not the property.** Auth was declared at zero
  twice before it was true, because the grep had a blind spot. When you
  claim a property, name the gate that fails when it doesn't hold — not
  the number that made you feel done.

## 3. Errors carry kinds; sentences are for people

- The boundary vocabulary is `common::error::{Error, Kind}`. Code matches
  a `Kind`; it never greps a sentence (`text.contains("NotFound")` is the
  anti-pattern the module doc records).
- **No new `Result<_, String>` at a boundary.** The residue is a
  burn-down, not a style to copy — `docs/ram.md`'s E1 owns its count.
- The house voice is not a refactor's opinion: `AGENTS.md`'s
  "User-facing strings" and the tales win. Sentences live in `Display`
  and are rendered at the door; nothing formats an error with `{:?}`
  where a person can see it.

## 4. State is passed, not found

- **Handler dependencies are compile-checked.** Typed state per service,
  `router(deps) -> Router` so the real layer stack is oneshot-testable
  in-crate (chunk's `serve.rs` is the model, tavla's `AppState` the
  template). A missing layer must be a compile error, not a runtime 500.
- `Extension` is for per-request values only (`UserClaims`, `ForUser`).
- **No new process-global singletons.** A handle belongs in state or in
  a parameter; the plane global (`Plane::current`) is being retired
  (N1 — `docs/ram.md` owns its count). A global tests cannot install is
  a global that ships untested.
- Locks go through `rlock`/`wlock`/`mlock`; `agent guards` is the gate
  (`docs/ram.md`, G1/G2).

## 5. Size is a review surface

- A function over ~150 lines needs a reason to grow; past ~300, split
  before you add. Witnesses (sizes at 2026-09-26, the `fn` line to its
  closing brace): `kurji::ends::media_get` (535 — one `MediaGet`
  extractor since 2026-09-12; the planner ladder is the rest),
  `lanli::pass::judge_pass` (297).
- More than five or six parameters is a struct — the eleven-parameter
  `session` function is `client::conn::session`'s `Session` today
  (`c71c364a`).
- A behavior-carrying file past ~1,500 lines splits by seam the next
  time you touch it; don't rewrite for size alone. The largest are
  grandfathered: `kurji/db/views.rs`, `lanli/pass.rs`, `kurji/db/def.rs`.
- The point is not tidiness: the giant units are where review goes
  shallow and bugs hide. Split when the seam is obvious.

## 6. Bytes: stream, or don't allocate

`docs/ram.md`'s rule is load-bearing; it is quoted here so no lane
re-litigates it:

1. The truth lives on disk; RAM holds compact indexes and hot records.
2. No allocation scales with the corpus on any periodic path — streams
   with bounded (≤ `CHUNK_MAX`) buffers or spool files.
3. Work per cycle is proportional to what changed, not what exists.
4. Hashes are `[u8; 32]`, ids `u64`, in memory; hex and proquint are door
   formats.
5. Canonical bytes have one producer and one owner; a new export path
   ships with a byte-identity assertion (`pool::canon` is the witness for
   serde_json's float quirk).
6. Never bump `zstd`/`blake3`/`fastcdc`/`serde_json` casually — read
   `common::spine::seal`'s module doc first; the cost is a silent
   re-seal of every dataset in the family.

## 7. Tests and findings

- **Bug fixes go red first**: a test that fails for the reported reason,
  then the fix.
- **The blind rule** (`AGENTS.md`) governs hunts: the author asserts what
  *should* happen and never reads the implementation. A failing cell is
  the deliverable, not a mistake to weaken.
- **Never flip an assertion to match observed behavior.** If the
  behavior is wrong the cell stays red; if the doc lied, that is its own
  finding.
- Every promise in `docs/promises.toml` names a test in the tree or a
  ratified deferral. Findings land in `docs/matrix.md`, dated, either
  way.
- New behavior ships with its test in the same commit. Test helpers live
  in `test_env` and never require a running dev lane.

## 8. Dependencies and the toolchain

- Workspace dependencies only: versions in the root `Cargo.toml`,
  referenced `workspace = true`; crates inherit `version.workspace`
  (`kurji`'s `0.2.0` is a rename leftover, not the pattern).
- **Git dependencies pin a `rev`, not a branch.** `proquint-rs`,
  `sonnerie`, `searxng-rs` and `postcard` ride `master`, and
  `static_init_macro` (via `sonnerie`) is already slated for rejection by
  a future rustc. A new git dependency needs a rev and one sentence for
  why the tree cannot own the code.
- The compiler is pinned (`rust-toolchain.toml`, nightly for now; the
  stable target is 1.97.1 — `docs/ram.md`, T1). Don't add nightly-only
  syntax or rustfmt options.
- Bare `cargo` works on a fresh clone, empty env, no web build: build
  scripts bake config, not the shell (`docs/ram.md`, T2). Keep it that
  way — it is what keeps rust-analyzer green.
- **A fresh worktree is not a fresh clone.** `samn-common` arrives empty,
  and `git submodule update --init samn-common` only does half the job:
  the nested `cc1101`/`nrf24` need it too, and `cc1101` is pinned to
  `3866990d`, a commit that is gone from the remote (`upload-pack: not our
  ref`). Fetch that pin from the main checkout's populated copy (`git -C
  samn-common/cc1101 -c protocol.file.allow=always fetch
  <main-checkout>/samn-common/cc1101 3866990d`, then `checkout` it), and
  `git -C samn-common reset --hard HEAD` — nested trees as well — puts back
  the files the aborted recursive run leaves deleted; without this the
  workspace does not load. `app check` needs one more uncommitted thing:
  `app/src-tauri/icons/` is gitignored and a fresh worktree has none, so
  `optics render` (or a copy from the main checkout) must run first. Two
  agents hit this on 2026-09-25 (worktrees 284 and 286).
- `target/` is not garbage-collected by this nightly, and `app/` has its
  own: `cargo clean` (root and `app/`) when the disk says so, and never
  commit built web output or generated config.
- The web is Svelte 4 by decision (`docs/ram.md`, deferred): don't mix a
  Svelte 5 experiment into feature work.

## 9. Docs tell the truth or they are bugs

- **A doc that lies is a bug.** When a claim drifts, fix the doc in the
  same commit that changed the tree; that is what the sweep dates are
  for (`AGENTS.md` included).
- **Plans say what will be built; records say what is true; ledgers own
  the residue.** Don't mix them (`docs/timeline.md` §5's own rule).
  Sweeping is for the contracts; a dated record is never edited.
- **One fact, one owner.** A fact lives in the doc that owns its seam;
  every other mention is a pointer to it. Two docs stating the same rule is
  the drift engine — the day it changes, one of them is already a lie. The
  owners are the rows of `docs/timeline.md` §5.
- **Prose carries the rule and the why; the code carries the how.** A
  sentence a pure refactor would falsify — a private function's name, a
  parameter list, a call chain, a line number — is mechanism, and it
  belongs in the comment beside that code or nowhere. Two readers' tests:
  *would a refactor edit this sentence?* (then it is too specific) and
  *would a behaviour change falsify it?* (then it is too vague). Live docs
  cite a **witness** — a test, a symbol, a generated file — not a position,
  because a witness survives a refactor and can fail, where a line number
  can only rot.
- **Perishables carry a date and a ref.** Status, counts and inventories
  name the day and the commit they were swept at: a dated lag is honest, an
  undated claim is a bug (`docs/timeline.md` §2's banner, `docs/notes.md`'s).
  Anything a tool can render is rendered, not written
  (`docs/ui/atlas.md`, `config/routes.toml`, the nginx templates).
- **A contract may name shape only as data, pinned by a test.** A wire
  format, a route table or a vocabulary is allowed to be exact
  (`docs/doc_format.toml`, `config/routes.toml`) — as a file something
  checks, never as prose a reader has to keep in step by hand.
- **Delete, don't archive.** A heavily superseded doc, or a transient one
  (a one-off review, a dated bench or incident note, a phase plan whose
  work has landed) whose findings are folded elsewhere, **is deleted in
  the same commit that supersedes it**. `docs/` is a working set, not a
  museum, and git history is the archive. A half-dead doc is worse than
  no doc: it is a place for the next reader to learn something untrue.
- **The one exception is an intentional record**, a doc whose own face
  says it is the record of a closed set (as `docs/family_implementation.md`
  does). It still goes when nobody reads it.
- **Every number is a claim**: date it and say how it was measured. A
  count with a moved goalpost, or the wrong spelling, is worse than no
  count.
- **Prefer structure to policing.** If a check exists only because a type
  cannot express the rule, fix the type. Where an audit must stay, it is
  a gate and it gets run (`docs/ram.md`'s meta-pattern).
- User-facing strings: the tales are the source, `first_boot.rs` is the
  reference.

## 10. Before you call it done

- [ ] `agent fmt` prints `fmt OK`, and `agent check --warnings` shows no warnings.
- [ ] The touched crate's tests green; `agent guards` clean; `agent nginx`
      when routing changed; `test matrix` when the engine did.
- [ ] Any spelling you migrated is deleted, or burn-downed with an owner.
- [ ] No new `Result<_, String>` boundary, no new global, no new
      corpus-sized transient.
- [ ] New behavior has its test; a bug fix went red first.
- [ ] Docs your change touched say the new truth; `promises.toml` and
      `matrix.md` reconciled if a promise moved.
- [ ] Any doc your change supersedes or obsoletes is deleted — not
      archived, not left to rot — unless it says it is a record.
- [ ] New user-facing strings are ones the tales would say.
