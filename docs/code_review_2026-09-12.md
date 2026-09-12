# Code review — 2026-09-12

Scope: commits `78400c39..916db8da` (nine commits), on top of the
2026-09-11 ledger. Read-only: diffs, the tree at HEAD, the docs the
commits restate. The ledger's Q1–Q8 landed in the commits just below
this window and are not re-litigated here.

## Closed since 2026-09-11

- **Q9, the rename residue** — `598e282d` deleted `TALEBOX_NODE` from the
  tree and made the one address left a named test instrument (`TALEBOX_AT`,
  used only by `honesty.test.js`'s Gate); `aa5c97be` gave the app the CLI's
  invite shape (`deny_unknown_fields`, red-first cell) and restated the
  last user-facing sentences; `47fb2177` swept "placement doc" out of
  first-party code, configs and the web UI — restoring two lasna
  assertions to *more* specific phrases, not flattening them. The
  `stack.nu` dead-record rewrite now asserts its replacement. **Still
  open:** the `Result<_, String>` burn-down (F5).
- **Q10, the directory door cost** — `599faa2c` replaced the per-request
  `read_dir`+parse with the in-memory `Shelf` (seeded once at open, kept
  by every accepted PUT; `the_index_is_a_map_and_survives_a_reopen`) and
  put every `/f/` route behind the tree's per-IP governor
  (`one_address_cannot_flood_the_directory`; the layer is outermost, so a
  flood never touches a body). **Still open:** the three oversized files
  (`slepau/auth/src/db/spine.rs`, `slepau/talebox/src/fed/node.rs`,
  `pool/src/head.rs`) are untouched.
- **Q11, doc claims the code doesn't hold** — `4abc36cc` fixed the
  doubled apostrophes, corrected progra's `rows_for` comment to match the
  whole-fold re-put, added lanli's byte-identity cell
  (`the_ref_writes_the_same_bytes_as_the_owned_copy`), and documented
  `DatasetPolicy.facts` as parsed-but-not-yet-obeyed.
- **Q12, the warm-cache warning gate** — the same commit gated counter's
  legacy walk and canon's `Done`/`classify` behind their feature (or
  test), and `scripts/agent.nu` now states that warnings are only as
  fresh as the compile. The "force the compile" alternative was not
  taken; the caveat is the chosen fix.
- **New work this window:** S2's read path (`78400c39`), F7's address
  road (`598e282d`), W8's lane checks (`599faa2c`), the drill's two real
  bugs — nginx's 60 s default and the client's hardcoded 30 s idle read
  (`f9417edd`), per-process test fixtures (`6c483bb1`), and
  `agent test lasna`'s doctest false red (`916db8da`).
- **Checked and honest:** `docs/dacru.md`'s family-first example against
  `session.rs::door_url`; promises 1/11/12/18's entries against
  `tests/it/promises.rs` and the tree; `docs/family_directory.md`'s run
  record (it names the stopped lane); `docs/testing.md`'s `TALEBOX_AT`
  claim (grep finds one caller).

## Findings

### F1 — The services banner still says kurji's reads are owed (medium)

- Where: `docs/family_services.md:10-12`
- What: The top status block says the bytes half's S0+S1 landed and
  "reads/307s/retirement owed". S2 landed in `78400c39` and the same
  file's kurji section (`:389`) says so. Only the S3 retirement is still
  owed; a reader who stops at the banner is told reads don't work.
- Fix: restate the banner as "the bytes half's S0–S2 built — reads
  materialize from the pool or answer a 307; the S3 retirement owed".

### F2 — The timeline's Q9 residue list is stale in two places (medium)

- Where: `docs/timeline.md:202-207`
- What: It says Q9's residue is "down to the `placement doc` sentences
  … and the app's laxer invite parser"; `47fb2177` swept the sentences and
  `aa5c97be` tightened the parser, both later in the same window. The
  next paragraph still names "kurji's bytes half" among the gaps that
  cost real money, though S2 landed in `78400c39`. Only the
  `Result<_, String>` burn-down survives.
- Fix: bump the entry — Q9 closed but for the burn-down, and kurji's
  remaining gap is S3's retirement.

### F3 — `media_get` grew deeper past the §5 witness line (medium)

- Where: `slepau/kurji/src/ends.rs:63-611` (549 lines, 9 parameters)
- What: `docs/best_practices.md:100` names `media_get` at 469 as a
  "past ~300, split before you add" witness. `78400c39` added two
  self-contained arms — `fare` → materialize, and `holder` → 307 —
  inside it, plus the `Original` read and two states. The arms decide;
  the ladder around them is untouched, which is exactly the seam a split
  wants.
- Fix: lift each arm into its own function (`restore_from_pool(ask)` and
  `holder_redirect(ask, path)`), leaving the handler the ladder; folding
  the paired states/request bits into a struct takes the parameter count
  back under §5's bar.

### F4 — The per-IP governor is open-coded a sixth time (low)

- Where: `slepau/talebox/src/directory.rs:860-867`; copies at
  `slepau/auth/src/serve.rs:113,122`, `slepau/chunk/src/serve.rs:89`,
  `slepau/lanli/src/serve.rs:169,178`, `slepau/lasna/src/server.rs:44`,
  `slepau/tavla/src/serve.rs:166`.
- What: `common::utils::rate_limit` supplies the numbers, but every door
  rebuilds `GovernorConfigBuilder::default().key_extractor(ClientIpKey)
  .per_millisecond(period).burst_size(burst).finish().unwrap()`. The new
  directory code follows the copy rather than closing the pattern Q1
  named for relay admission.
- Fix: one `common` helper (`governor_layer(per_second, burst)`, or the
  finished config) and the eight builders become one line each.

### F5 — One new public `Result<_, String>` (low)

- Where: `slepau/kurji/src/db/blobs.rs:298-302`
- What: `pub fn materialize(...) -> Result<PathBuf, String>`, in a
  `pub mod` (`slepau/kurji/src/db/mod.rs:19`). The window adds two such lines in all (the
  other is internal), against 135 in the range the 2026-09-11 ledger
  measured — the burn-down moved, but §3 says not to deepen the seam the
  same window you keep it open.
- Fix: on the next touch, give `blobs` a small error enum (or
  `common::error::Error`) and map it at the door; not worth a commit of
  its own.

### F6 — W8's promised matrix entry never landed (low)

- Where: `docs/family_directory.md:629-637` (the write set names
  `docs/matrix.md` and `docs/family.md`)
- What: `git show --stat 599faa2c` touches neither, and `docs/matrix.md`
  has no W8/directory entry. The plan promised the row "either way"
  before the lane run; the run is honestly recorded as owed, but the
  catalog half of W8 is still absent.
- Fix: land the dated matrix entry with the full `test fed` run, or say
  in the write set that the entry waits on that run.

### F7 — The `tests/it` count is two behind (low)

- Where: `docs/testing.md:45` and `:110` say 209 tests
- What: `slepau/talebox/tests/it` now holds 211 `#[test]`/`#[tokio::test]`
  functions (no `#[ignore]`, none cfg-gated) — exactly the two cells this
  window added (`kurji_bytes.rs`, `fed_boot::a_boot_leaves_the_epoch_alone`).
- Fix: bump to 211 when the line is next touched.

## LOC

- Window (`78400c39^..916db8da`): 137 files, +2172/−550. Added lines by
  path: Rust production 1450, Rust test 254 (≈5.7:1), Nushell 211,
  web code 24, web test 7, docs/other 226.
- Repo (tracked, `wc -l`): Rust 247,994 production / 55,444 test ≈ 4.5:1;
  JS/MJS/Svelte 59,445 / 14,844 ≈ 4.0:1.
- Method: path classification (`*/tests/*`, `*tests.rs`, `test.rs`,
  `test_env.rs`, `fixture*`, `*.test.js`); inline `#[cfg(test)]` counts as
  production, the same convention the 2026-09-11 ledger used.

## Verdict

The window is disciplined: no high findings, and the two docs-lies are
status drift rather than mechanism drift. The code-side subjects are
`media_get`'s size and the governor built by hand for the sixth time —
both next-touch work. The best of the window is what the ledger asked
for: one bytes decision (`fare`) instead of scattered 404s, a shelf that
makes a page a page, and a drill that ran again and caught two real
production bugs doing it.
