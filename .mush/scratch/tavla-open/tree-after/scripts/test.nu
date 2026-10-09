#!/bin/nu

# The suites. `test e2e` is real nginx + real services on the stack lane,
# driven by a headless node client (web/e2e/*.test.js). `test fed` is the
# two-node lane: two `talebox` boxes, two households, one record.
# See docs/testing.md.

use env.nu *
use stack.nu *
use fed.nu *
use drill.nu *
use build.nu [cargo_profile]

# The suites' lane homes, off the one lane registry (stack.nu's `lanes`,
# docs/dedup_2026-08-30.md 1.2) — a suite that invents a directory is a
# suite `dev status --all` can't see and `dev down --all` can't clean up.
def e2e_dir [] { (lanes).e2e.home }
def app_e2e_dir [] { (lanes).app_e2e.home }

# The dataset the head assertions seal into. Bare, with no `[datasets.*]`
# line, so it has no pen: what is under test here is the wire's high-water
# comparison, not the one-writer rule — walkthrough 1 below drives that.
const FED_DATASET = "fed_probe"

# The dataset the walkthroughs move a *pen* on: chunk's own. The join body
# (fed.nu's `fed_join_body`) names north in `[datasets.chunk] write`, so this
# is the one dataset in the lane that has a pen to move at all.
const FED_PEN = "chunk"

# The datasets walkthrough 3 writes on both sides of a dropped link: one per
# household, `parted_<quint>`, each named as its own `write` by the join body,
# because the whole point is that neither box touches the other's while they
# can't see each other. The name (fed.nu's `FED_PARTED`) is imported by
# `use fed.nu *`; this file builds the per-side names from the quints.

# Walkthrough 2's session. The first user registered on an empty box becomes
# its super admin, which is the one login this lane can arrange without a
# human — and it is minted at north, which is the box that then dies.
const FED_USER = "alice"
const FED_PASS = "alice-pass-1"

# The suite skeleton `test e2e`/`test app`/`test fed` share
# (docs/dedup_2026-08-30.md 2.6): run the checks, count the failures, tear
# the lane down *whatever happened*, and only then fail the run.
def run_suite [
	label: string # what the verdict lines call the suite
	checks: closure # returns a failure count; a throw counts as one
	teardown: closure
	--logs: string = "" # where to point a human on failure
] {
	let failures = (try { do $checks } catch {|e| print $e; 1 })
	do $teardown
	if $failures != 0 {
		print ""
		print $"($label) failed \(($failures) check\(s\)\). Logs: ($logs)"
		# error make (not exit): fails `nu -c` runs without killing an
		# interactive shell that sourced scripts/source.nu
		error make {msg: $"($label) failed"}
	}
	print ""
	print $"($label) passed."
}

# One `node --test` invocation per file, in the given order, on purpose: the
# *first* register on a fresh db bootstraps the super admin + Default site,
# and auth's rate limiter is per-ip for the whole run. `node --test <glob>`
# would sort the files and run them concurrently. `--flags` are extra
# `node` arguments for one file (e.g. the webview lane's resolve hook).
#
# **Every file gets run, and the return is how many of them failed.** The
# trap this closes: nushell raises a non-zero exit as an error, so the bare
# `with-env { … }` call aborted the loop at the first red file, and
# `run_suite` counted the wreck as one check however many files were left.
# The app lane was that wreck: the loop stopped inside shell.test.js and no
# TAP from shell_weather.test.js or webview.test.js ever printed, so a suite
# that never ran read exactly like one that passed.
#
# The count is *files*, not tests: `node --test` exits 1 for a red file
# whatever the number of red tests in it, and the test count lives only in
# that file's TAP, which has streamed past by the time the exit code is
# known (re-reading it means buffering the output a human is watching, and
# parsing a report format we don't own). The line printed per failed file
# says which TAP to read.
def node_tests [
	files: list<string>
	suite_env: record
	--flags: list<string> = []
]: nothing -> int {
	mut failed = 0
	for f in $files {
		# Catch, don't let the loop die: the code is kept and the file's own
		# output still streams to the console as it runs.
		let code = (try {
			with-env $suite_env { ^node --test ...$flags $f }
			0
		} catch {|e|
			# A red file carries `exit_code`. Anything else (no `node`, a bad
			# flag) is a failure too, and 1 keeps the lane red without
			# inventing a code — but it says so first, instead of counting a
			# file that never ran as a suite that failed.
			if ($e | get -o exit_code) == null {
				print $"[node_tests] ($f) did not run: ($e.msg? | default 'error above')"
			}
			($e | get -o exit_code) | default 1
		})
		if $code != 0 {
			$failed = $failed + 1
			print $"[node_tests] ($f) failed \(exit ($code)\) — the files after it still run."
		}
		# Kept on purpose (audit 2026-09-16): auth's limiter is per-ip for the
		# whole run, and the first register on a fresh db is the super-admin
		# bootstrap — one file's spent requests must not be the next file's
		# first. The long form is the comment above this function.
		sleep 1sec
	}
	$failed
}

# `cargo nextest run -p <package>`, then the doctests nextest deliberately
# doesn't run. One process per test, a hang killed and named on
# `.config/nextest.toml`'s clock (docs/testing.md). `--features` names a
# suite the manifest default does not carry (`test unit tavla --features
# web-search`); `samn` carries its own below, because without `radio` the
# lane would report success over zero tests (slepau/samn/Cargo.toml).
export def "test unit" [package: string, --features: string = ""] {
	load_env_dev
	no_incremental
	require_nextest

	let feats = if ($features | is-empty) and $package == "samn" { "radio" } else { $features }
	run_unit [-p $package] [] $feats
}

# The one shape the unit command runs in: nextest first, its transcript kept
# (a dev typed this), doctests after — only when no filter was given, since
# a doctest carries no module path for one to match.
def run_unit [pkg: list<string>, wanted: list<string>, features: string] {
	cap_tokio_workers
	let feats = if ($features | is-empty) { [] } else { [--features $features] }
	let run = (do { cargo nextest run ...$pkg ...$feats --no-fail-fast ...$wanted } out+err>| complete)
	if ($run.stdout | is-not-empty) { print --no-newline $run.stdout }
	if $run.exit_code != 0 { exit $run.exit_code }
	if ($wanted | is-empty) {
		let docs = (do { cargo test ...$pkg ...$feats --doc --quiet ...$wanted } out+err>| complete)
		if ($docs.stdout | is-not-empty) { print --no-newline $docs.stdout }
		if $docs.exit_code != 0 { exit $docs.exit_code }
	}
}

# `cargo bench -p <package>`. A bench that lives behind a feature (tavla's
# `conversation` is `required-features = ["bench"]`) says so on the call:
# `test bench tavla --features bench`.
export def "test bench" [package: string, --features: string = ""] {
	load_env_dev
	no_incremental

	if ($features | is-empty) {
		cargo bench --package $package -- --nocapture
	} else {
		cargo bench --package $package --features $features -- --nocapture
	}
}

# The matrix — docs/matrix.md's one entry point over its three floors.
# Bare, it runs floor A: the named in-process cells
# (slepau/talebox/src/fed/tests/matrix.rs, plus the conn-driver cells
# beside it in conn_driver.rs), milliseconds to seconds each.
# `--soak N` is floor C, the lottery: N rolls of the parametrized cells at
# random coordinates, base seed printed so a run reproduces after the fact
# (`--seed` pins it). `--cell <name>` will run one floor B cell against
# real boxes once floor B exists; the catalog is in docs/matrix.md.
export def "test matrix" [
	--soak: int # floor C: this many random-coordinate rolls
	--seed: int # pin the soak's base seed (a losing ticket's replay)
	--cell: string # floor B: one named cell against real boxes (planned)
] {
	load_env_dev
	no_incremental
	cap_tokio_workers

	if ($cell | is-not-empty) {
		error make {msg: $"floor B isn't built yet — no cell '($cell)' to run; the catalog and its build order are in docs/matrix.md"}
	}
	if ($soak | is-not-empty) {
		# ~12 s a roll on the measured budget — say the bill before running it.
		print $"the soak: ($soak) roll\(s), roughly ($soak * 12 // 60) min — every roll prints before it runs; silence is a wedge."
		$env.MATRIX_SOAK = ($soak | into string)
		if ($seed | is-not-empty) { $env.MATRIX_SEED = ($seed | into string) }
		cargo test -p talebox --lib fed::tests::matrix::the_matrix_soak -- --ignored --nocapture
	} else {
		# Two filters, OR'd by libtest: the named matrix cells, and the
		# conn-driver cells (real client core against real chunk doors).
		cargo test -p talebox --lib -- fed::tests::matrix:: fed::tests::conn_driver::
	}
}

# The full stack, then the suite against it. `--one-binary` runs the
# identical tests against one `talebox` process instead of three services.
# The per-service set carries tavla: `tavla_sync.test.js` drives its doors
# and its stream for real (the other suites never dial it).
export def "test e2e" [--release, --one-binary] {
	load_env_dev
	no_incremental

	let cargo = (cargo_profile $release)
	print "[e2e] building the headless client…"
	cargo build ...$cargo.args -p client --features conn --bin client_headless

	let stack = (stack up --dir (e2e_dir) --release=$release --one-binary=$one_binary --label "e2e" --services "auth,chunk,kurji,tavla")

	let e2e_env = {
		E2E_BASE: $stack.node
		E2E_BASE_WS: $stack.ws
		E2E_CORE_BIN: $"($env.PWD)/target/($cargo.profile)/client_headless"
		# Key first: the stack's family, never an address. The client boots
		# from the root plus the signed record; `TALEBOX_DIRECTORY=0` keeps
		# the boot from asking a real directory.
		TALEBOX_ROOT: $stack.root
		TALEBOX_RECORD: $stack.record
		# The same family with its box at a dead address: the suite's
		# "nobody home" halves are key-first too, so they queue under the
		# family's own journal and drain to the real record on reunion.
		E2E_DEAD_RECORD: $stack.dead_record
		TALEBOX_DIRECTORY: "0"
	}

	run_suite "E2E" {
		print "[e2e] running tests…"
		# The three acceptance files first, then the promise-level ones, for
		# the same reason `node_tests` keeps the order: each registers its own
		# site user and needs the super admin stack.test.js bootstrapped.
		node_tests [
			web/e2e/stack.test.js
			web/e2e/core.test.js
			web/e2e/kurji_offline.test.js
			web/e2e/sync.test.js
			web/e2e/honesty.test.js
			web/e2e/inbox.test.js
			web/e2e/one_login.test.js
			web/e2e/tavla_sync.test.js
		] $e2e_env
	} {|| stack down --dir $stack.dir } --logs $"($stack.dir)/logs/"
}

# The app shell, headless, over the real stack: web/e2e/shell.test.js drives
# `app_headless` (the shell minus the webview) against nginx + auth/chunk/kurji,
# and owns the door — nginx stops and returns mid-scenario (airplane mode as a
# scenario step, not a mock). See docs/app_testing.md. Then shell_weather.test.js
# runs the same shell behind the tcima shim (`stack up --weather`) for what a
# signal can't express: a slow, silent or flapping door (docs/net_testing.md,
# instrument 2, step 5). Lane 2 (web/e2e/webview.test.js) puts the *real*
# bridge.js, store.js and SocketDB on the same bin: the member's own views,
# offline creates and the drain home.
export def "test app" [--release] {
	load_env_dev
	no_incremental

	let cargo = (cargo_profile $release)
	print "[app] building the headless shell…"
	# The app is its own cargo workspace (app/), deliberately outside the
	# root one — hence the manifest path and its own target dir.
	cargo build ...$cargo.args --manifest-path app/src-tauri/Cargo.toml --features headless --bin app_headless

	let stack = (stack up --dir (app_e2e_dir) --release=$release --label "app" --seed "ada:ada-pass-1" --weather)

	let e2e_env = {
		E2E_BASE: $stack.node
		E2E_BASE_WS: $stack.ws
		E2E_APP_BIN: $"($env.PWD)/app/target/($cargo.profile)/app_headless"
		# Key first: the shell boots from the stack's root and record, never
		# from a URL (docs/family_client.md, F5). `TALEBOX_DIRECTORY=0` keeps
		# the boot hermetic.
		TALEBOX_ROOT: $stack.root
		TALEBOX_RECORD: $stack.record
		TALEBOX_DIRECTORY: "0"
		# The test owns the door: it kills nginx by this pid file and respawns
		# it with `nginx -p <dir>` (web/e2e/door.mjs).
		E2E_STACK_DIR: $stack.dir
		# The weathered door: the same nginx behind the tcima shim. The weather
		# scenarios' shell lives behind it and turns the dial over the control
		# port (web/e2e/weather.mjs); the direct door above stays what
		# shell.test.js runs against, unchanged.
		E2E_WEATHER_BASE: $stack.weather.door
		E2E_WEATHER_BASE_WS: ($stack.weather.door | str replace "http://" "ws://")
		E2E_WEATHER_CONTROL: ($stack.weather.control | into string)
		E2E_USER: "ada"
		E2E_PASS: "ada-pass-1"
	}

	run_suite "App lane" {
		print "[app] running scenarios…"
		# shell.test.js leaves the door standing \(its `after` restores nginx\),
		# and the weather file starts from clear skies on the same stack.
		let scenarios = (node_tests [web/e2e/shell.test.js web/e2e/shell_weather.test.js] $e2e_env)
		# Lane 2, on the same stack and door: the real bridge and the real
		# stores over a fresh app_headless. Node can't resolve the bundles'
		# aliases (`@stores/…`) without the hook (web/e2e/aliases.mjs).
		# Summed on purpose: `run_suite` fails the lane on this closure's
		# *value*, so returning lane 2's count alone would let a red
		# shell.test.js pass as green — the same hiding trick as a failing
		# file aborting `node_tests`, one level up.
		$scenarios + (node_tests [web/e2e/webview.test.js] $e2e_env --flags ["--import" "./web/e2e/aliases.mjs"])
	} {|| stack down --dir $stack.dir } --logs $"($stack.dir)/logs/"
}

# ── the drill: a library moves in ──────────────────────────────────────

# The box the drill raises, and the person who owns it. The first user
# registered on an empty box is its super admin, which is the one login a
# lane can arrange without a human.
const DRILL_USER = "ada"
const DRILL_PASS = "ada-pass-1"

# The scrub is daily by default (the `storage.scrub_every` setting, whose
# installer alias is still POOL_SCRUB_EVERY_SECS) and the drill has to watch
# one finish. The setting changes the schedule and nothing else — the pass it
# runs is the pass a family's box runs.
#
# Ten seconds, not the forty-five this lane carried: the poll below waits for
# a scrub to have *happened*, and every second between passes is a second the
# lane spends on the box's clock instead. Ten and not one, because a pass
# re-hashes the whole pool, and the wait is bounded underneath by the screen's
# own 30s cache (`vreji::safety::SCREEN_TTL_SECS`), which no lever here moves:
# a smaller cadence would buy seconds off the schedule and none off the wait.
const DRILL_SCRUB_SECS = "10"

# How long the screen may take to come round: one scrub cadence, the screen's
# own 30s cache when a poll lands just inside it, and a 5s poll tick — a
# minute and a half for the three, and room for a loaded box.
const DRILL_PATIENCE = 90sec

# How long the kill leg may take to watch a third of the resume land. Sized
# for the biggest corpus the lane is asked to carry (`--gb 4`, or a real
# library through `--from`): this one is work, not a schedule, and the node's
# own count is what decides when it is done.
const DRILL_KILL_PATIENCE = 4min

def drill_dir [] { (lanes).drill.home }

# The corpus lives *outside* the lane home: `stack up` wipes its directory,
# and regenerating a library on every run is the difference between a lane
# you re-run and a lane you run once.
def drill_corpus_dir [] { ".tmp/drill_corpus" }

# The end-to-end drill: a library moves in through every door dacru has,
# nothing is babysat, and then the run is judged.
#
# The property under test is *unattended*. Nothing below waits for a
# person, and nothing waits on a clock either — where a step needs the box
# to settle, the lane asks the box (the have-protocol, the safety screen)
# and waits on its answer. The judgement is one comparison in three parts:
# every file on disk was either carried or written down, the node holds
# what was carried, and a second run moves nothing.
#
#   test drill              # ~300MB, a couple of thousand files
#   test drill --gb 4       # the size a real phone backup arrives in
#   test drill --from ~/Pictures   # the owner's own library
#   test drill --keep       # leave the box standing to poke at
#
# The multi-GB run against a real family library is the owner's to do; what
# this lane runs by default is a corpus small enough to finish here.
export def "test drill" [
	--release
	--gb: float = 0.3 # roughly this many GB of generated corpus
	--from: string = "" # a real library for the ingest leg instead
	--keep # leave the box and the corpus standing
] {
	load_env_dev
	no_incremental

	let cargo = (cargo_profile $release)
	print "[drill] building dacru…"
	cargo build ...$cargo.args --bin dacru
	let dacru = $"($env.PWD)/target/($cargo.profile)/dacru"

	let corpus = (drill_corpus (drill_corpus_dir) --gb $gb --from $from)
	# The scrub knob rides the environment into the spawned box — the one
	# thing this lane changes about how the node runs, and it says so below.
	let stack = (with-env {POOL_SCRUB_EVERY_SECS: $DRILL_SCRUB_SECS} {
		stack up --dir ($env.PWD | path join (drill_dir)) --release=$release --one-binary --label "drill" --seed $"($DRILL_USER):($DRILL_PASS)"
	})
	# The leased home, not the registry base: the corpus lives outside it
	# (`drill_corpus_dir`), dacru's data inside.
	let t = ($stack.dir | path expand)
	let node = $stack.node
	let data = $"($t)/dacru"
	mkdir $data
	let cookie = (fed_session $node $DRILL_USER $DRILL_PASS)

	run_suite "Drill" {
		if ($cookie | is-empty) {
			error make {msg: "couldn't sign in as the box's owner — nothing to drill"}
		}
		drill_legs $dacru $data $node $cookie $t $corpus $stack.root $stack.record
	} {||
		if $keep {
			print $"[drill] left standing at ($node) — `stack down --dir ($t)` when you're done."
		} else {
			stack down --dir $t
		}
	} --logs $"($stack.dir)/logs/"
}

# The stream, then the judgement. Returns the failure count `run_suite`
# wants.
def drill_legs [
	dacru: string
	data: string
	node: string
	cookie: string
	t: string
	corpus: record
	root: string
	record: string
]: nothing -> int {
	mut bad = 0
	let began = (date now)

	print ""
	print $"[drill] corpus: ($corpus.mode) — (drill_count $corpus.files) files, (drill_bytes $corpus.bytes)"
	if $corpus.mode == "generated" {
		print "[drill]   JPEG magic over random bytes: the shapes an ingest survives, not real pictures. `--from <dir>` points it at a real library."
	}
	# The limiter, said out loud (docs/timeline.md, the camping trip): a drill that
	# quietly removes it is no longer measuring what a person would hit.
	print "[drill] doors pushed: /kurji/ingest/{have,blobs,tree}. kurji carries no per-ip limit at all — `common::utils::rate_limit` is wired into chunk and auth only — so the bulk here is unpaced by construction, not by a knob."
	print "[drill] the lane also runs with RATE_LIMIT_FACTOR=1000 (scripts/stack.nu), which lifts chunk's and auth's 1-per-2s cap. The only call it would have paced is the login; unset, the run below would look the same and start two seconds later."

	print ""
	print "[drill] the stream — one command after another, nothing babysat:"
	# Key first, like the app and every lane (F7): the root key names the
	# family, the lane's signed record is the road (handed over the same
	# `TALEBOX_RECORD` spelling the e2e suites use), and the session lands
	# under `families/<hex root>/token` — not the no-family `<data>/token`.
	with-env {TALEBOX_RECORD: $record} {
		drill_dacru $dacru $data [login $DRILL_USER --family $root] --stdin $DRILL_PASS | ignore
	}
	if not ($"($data)/families/($root)/token" | path exists) {
		print "  ✗ signed in"
		return 1
	}

	let t0 = (date now)
	let ingest = (drill_dacru $dacru $data [ingest $corpus.library --yes])
	let ingest_took = ((date now) - $t0)
	$bad = $bad + (fed_check "the library went in" ($ingest.exit_code == 0) (drill_took $ingest_took))

	let watched = (drill_dacru $dacru $data [watch $corpus.later --once])
	$bad = $bad + (fed_check "a watch pass carried a new folder" ($watched.exit_code == 0))

	let takeout = (drill_dacru $dacru $data [takeout $corpus.takeout])
	$bad = $bad + (fed_check "the Takeout door landed its photos" ($takeout.exit_code == 0))

	print ""
	print "[drill] the judgement:"

	# ── every file accounted for ────────────────────────────────────────
	#
	# The bug this drill exists to catch is a file that was neither carried
	# nor written down. So the three accounts are compared, not trusted:
	# what is on disk, what the manifest says was carried, and what the
	# receipt says was left behind and why.
	let out = (drill_out $data $corpus.library)
	if $out == null {
		print "  ✗ every file is accounted for  — dacru left no manifest for the library"
		return ($bad + 1)
	}
	let disk = (drill_walk $corpus.library)
	let manifest = (drill_manifest $out.manifest)
	let receipt = (drill_receipted $out.receipt)
	let written = ($manifest | get path | append $receipt.paths)
	let unexplained = (drill_only_in ($disk | get rel) $written
		| where {|rel| not (drill_covered $rel $receipt.dirs) })
	# An empty walk would make every comparison below true and mean
	# nothing, so it is a failure and not a pass.
	$bad = $bad + (fed_check "every file is accounted for" (($unexplained | is-empty) and ($disk | is-not-empty))
		$"(drill_n ($disk | length) 'file' 'files') on disk, (drill_count ($manifest | length)) carried, (drill_count ($receipt.paths | length)) written down, (drill_n ($receipt.dirs | length) 'folder' 'folders') skipped(if ($unexplained | is-empty) { '' } else { $' — nobody says anything about ($unexplained | first 5 | str join ', ')' })")
	$bad = $bad + (fed_check "your node refused nothing" ($receipt.refused | is-empty)
		$"(drill_n ($receipt.refused | length) 'refusal' 'refusals')")

	# ── the node holds what was carried ─────────────────────────────────
	#
	# Asked of the have-protocol, which is the node's own index — not of a
	# stat on its disk. A blob the store holds with no record is exactly
	# the thing that door is honest about.
	let hashes = ($manifest | where {|e| ($e | get -o blake3) != null } | get blake3 | uniq)
	let missing = (drill_missing $node $cookie $hashes)
	$bad = $bad + (fed_check "your node holds every one of them" ($missing | is-empty)
		$"(drill_count ($hashes | length)) blobs for (drill_count ($manifest | length)) paths, (drill_count ($missing | length)) missing")

	# The other two doors, asked the same way. Each keeps its own manifest
	# under the data dir, so "the node holds it" is one question with
	# three answers, not three questions.
	let later = (drill_out $data $corpus.later)
	let later_missing = if $later == null { ["no manifest"] } else {
		drill_missing $node $cookie (drill_manifest $later.manifest | get blake3 | uniq)
	}
	$bad = $bad + (fed_check "…and the folder the watch pass found" ($later_missing | is-empty)
		$"(drill_count ($later_missing | length)) missing")

	let shot = (drill_out $data $corpus.takeout --kind "takeout")
	let shot_photos = if $shot == null { [] } else { drill_manifest $shot.manifest }
	let shot_missing = if $shot == null { ["no manifest"] } else {
		drill_missing $node $cookie ($shot_photos | get blake3 | uniq)
	}
	$bad = $bad + (fed_check "…and the photos Google gave back" ($shot_missing | is-empty)
		$"(drill_n ($shot_photos | length) 'photo' 'photos'), (drill_count ($shot_missing | length)) missing")

	# ── a re-run moves no bytes ─────────────────────────────────────────
	#
	# Content addressing makes the wire idempotent, so resuming is just
	# running again (`dacru/src/ingest.rs`). Measured at the door: the
	# access log counts *requests*, which is the only place a byte that
	# moved can't hide — a send with nothing missing skips the door.
	#
	# The window opens only after the previous legs are quiet: a request
	# the client gave up on keeps working server-side, and its bytes and
	# its log line can land after the command that asked for them
	# returned (`drill_settle`).
	drill_settle $t
	let posts_before = (drill_ingest_posts $t)
	let store_before = (drill_store $t)
	let again = (drill_dacru $dacru $data [ingest $corpus.library --yes])
	let moved = ((drill_ingest_posts $t) - $posts_before)
	let store_after = (drill_store $t)
	$bad = $bad + (fed_check "running it again moves nothing"
		($again.exit_code == 0 and $moved == 0 and $store_after == $store_before)
		$"(drill_count $moved) calls to the blob door, (drill_bytes ($store_after.bytes - $store_before.bytes)) landed")

	# ── kill -9 mid-send, then run it again ─────────────────────────────
	#
	# M1's acceptance (docs/anchor.md), at library scale. The kill waits on
	# the node's own count of what has landed, never on a clock: it has to
	# fall while blobs are still arriving, and only the node can say that.
	let killed = (drill_kill_leg $dacru $data $node $cookie $t $corpus)
	$bad = $bad + $killed.bad

	# ── the pool and the screen ─────────────────────────────────────────
	#
	# One box is one household, and `blobs = 2` across households is
	# unsatisfiable there — the shortfall amber the screen carries is a
	# *state, never an error* (`slepau/vreji/src/safety.rs`, and
	# `backup::durability` says the same). So the drill asks for the
	# strongest thing a pool of one can be: nothing red, and no amber but
	# that one. Any other row lit is a failure.
	print "  · waiting for the scrub and the screen…"
	let settled = (fed_until --within $DRILL_PATIENCE --every 5sec {
		let s = (drill_safety $node $cookie)
		$s != null and ($s | get -o scrub) != null and (drill_screen_ok $s)
	})
	let screen = (drill_safety $node $cookie)
	let scrub = (if $screen == null { null } else { $screen | get -o scrub })
	$bad = $bad + (fed_check "the pool's scrub came back clean" ($scrub != null and $scrub.corrupt == 0)
		(if $scrub == null { "no scrub has run yet" } else { $"(drill_count $scrub.checked) sealed blobs, (drill_count $scrub.corrupt) corrupt" }))
	$bad = $bad + (fed_check "the safety screen is as green as one box gets" $settled
		(if $screen == null { "the screen didn't answer" } else { drill_screen_say $screen }))

	let throttled = (drill_throttled $t)
	$bad = $bad + (fed_check "nobody was throttled on the way in" ($throttled == 0)
		$"(drill_count $throttled) × 429 in the door's log")

	let took = ((date now) - $began)
	print ""
	print $"(drill_count $corpus.files) files, (drill_bytes $corpus.bytes) — (drill_took $took), the library itself in (drill_took $ingest_took)."
	print $"(drill_n (drill_blobs $t | length) 'blob' 'blobs') on your node. Scrub (if ($scrub != null and $scrub.corrupt == 0) { 'clean' } else { 'unproven' }), screen (if $screen == null { 'silent' } else { drill_screen_say $screen })"
	# Two different questions, and the drill answered both: the pool's
	# scrub re-hashes the sealed database snapshots, while the photos' own
	# bytes are the have-protocol's answer above. A scrub says nothing
	# about a blob it never sealed.
	$bad
}

# The kill-and-resume leg, on its own folder so the main library's
# accounting isn't reading a half-finished run.
def drill_kill_leg [
	dacru: string
	data: string
	node: string
	cookie: string
	t: string
	corpus: record
]: nothing -> record {
	let logs = $"($t)/logs"
	let before = (drill_blobs $t)
	drill_spawn $dacru $data [ingest $corpus.resume --yes] $logs "resume"

	# A third of the way through is where the kill wants to fall: far
	# enough that the resume has to skip real work, early enough that
	# there is real work left. The node's count is what says so — the
	# alternative is a sleep, and a sleep is a guess.
	mut hashes = []
	let deadline = ((date now) + $DRILL_KILL_PATIENCE)
	mut alive = true
	while $alive and (date now) < $deadline {
		if ($hashes | is-empty) {
			let o = (drill_out $data $corpus.resume)
			if $o != null {
				$hashes = (drill_manifest $o.manifest | get blake3 | uniq)
			}
		} else {
			let landed = (($hashes | length) - ((drill_missing $node $cookie $hashes) | length))
			if ($landed * 3) >= ($hashes | length) { break }
		}
		$alive = (pid_alive $"($logs)/resume.pid")
		sleep 100ms
	}
	# -9, not -TERM: the point of the leg is that nothing got a chance to
	# tidy up — no flush, no last line in the receipt, no goodbye.
	kill_pidfile $"($logs)/resume.pid" --signal "-KILL"
	# …and the pid file goes with it, or `dev status --all` reports a
	# corpse for the rest of the lane's life.
	rm -f $"($logs)/resume.pid"
	# Counted *after* the kill, so "mid-send" is a fact about the corpse
	# and not about what the poll happened to see a moment before.
	let caught = (($hashes | length) - ((drill_missing $node $cookie $hashes) | length))

	let resumed = (drill_dacru $dacru $data [ingest $corpus.resume --yes])
	let after = (drill_blobs $t)
	let still = (drill_missing $node $cookie $hashes)
	let landed = (drill_only_in $after $before)
	let extra = (drill_only_in $landed $hashes)
	mut bad = 0
	$bad = $bad + (fed_check "kill -9 mid-send, then run it again"
		($resumed.exit_code == 0 and ($still | is-empty) and $caught > 0 and $caught < ($hashes | length))
		$"the kill fell at (drill_count $caught) of (drill_count ($hashes | length)) blobs, (drill_count ($still | length)) missing after")
	# The store is content-addressed, so a duplicate can't be a second
	# file — what a resume could do wrong is land bytes nobody asked for.
	# The run's own receipt is the one blob that legitimately isn't a
	# photo (`send::converge_receipt`).
	$bad = $bad + (fed_check "nothing lost, nothing extra" (($extra | length) <= 1)
		$"(drill_n ($hashes | length) 'file' 'files') landed once, and (drill_n ($extra | length) 'blob' 'blobs') besides — the run's own receipt")
	{bad: $bad, caught: $caught}
}

# ── the two-node lane ──────────────────────────────────────────────────

# One assertion. Prints a `✓`/`✗` line and returns 1 for a failure, so the
# suite runs every check and then exits non-zero once, instead of stopping at
# the first — on a lane this slow, "and the other five?" is worth the wait.
def fed_check [name: string, ok: bool, detail: string = ""]: nothing -> int {
	let mark = if $ok { "✓" } else { "✗" }
	let tail = if ($detail | is-empty) { "" } else { $"  — ($detail)" }
	print $"  ($mark) ($name)($tail)"
	if $ok { 0 } else { 1 }
}

# **An assertion this lane cannot reach yet, named out loud.**
#
# A walkthrough encoded up to its last leg and then quietly stopping is a
# passing test that asserts nothing, which is worse than no test: it reads
# like coverage. So the leg is printed, with the reason it isn't reachable
# and the thing that would make it reachable, and it counts as neither a
# pass nor a failure. Every one of these is listed in docs/testing.md.
def fed_pending [name: string, why: string]: nothing -> int {
	print $"  · pending: ($name)"
	print $"      ($why)"
	0
}

# Two `talebox` boxes in two households on one record — plus, for
# walkthrough 5, a third in a glovebox — M1's acceptance and the plan's five
# failure walkthroughs run against them. Brings the lane up, asserts, always
# tears it down, and exits non-zero on any failure.
#
# Slow by nature, not by accident: the wire's beacon cadence is 20s
# (`fed::BEACON_SECS`) and doc/head convergence is two of them, so a run is
# minutes rather than seconds. Nothing here needs a TTY.
#
#   test fed          M1 + walkthroughs 1-5  (~7 min)
#   test fed --m1     M1 only, the fast smoke (~70 s)
export def "test fed" [
	--release
	--m1 # stop after M1's acceptance; skip the five walkthroughs
] {
	load_env_dev
	no_incremental

	let lane = (fed up --release=$release --label "fed")
	# `fed_alive`/`fed_door_answers` — and the walkthroughs that call them —
	# take only a node name and derive their ports from `TALEBOX_LANE_SHIFT`
	# alone. `fed up` lands the lease's shift in this frame (`--env`); this
	# line is the same fact where the bare readers live, so a lane that
	# stepped past shift 0 asks *its* ports and never the busy lane's.
	$env.TALEBOX_LANE_SHIFT = ($lane.shift | into string)
	let t = $lane.dir
	let north = $lane.nodes.north
	let south = $lane.nodes.south

	run_suite "Two-node lane" {
		print ""
		print "[fed] M1 acceptance:"
		mut bad = 0

		# ── 1. both boxes up, holding one connection ──────────────
		#
		# Asked of `talebox status`, which is the command M1's acceptance
		# names — "is my replica current?", off the merged `fed/*` records —
		# and not of the log. A peer with a row in that view is a peer this
		# box has heard beacon, which is the only definition of "holds the
		# wire" that survives a wording change in a log line.
		let wired = (fed_until --within (wire_round) {
			((fed_peer $t north $south.name --profile $lane.profile) != null) and ((fed_peer $t south $north.name --profile $lane.profile) != null)
		})
		$bad = $bad + (fed_check "both boxes hold the wire" $wired
			$"north↔south, ($north.name)↔($south.name)")

		# …and the view answers the question in a sentence, not a shrug: each
		# box has the other on the epoch it is really on. A federation of one
		# reports "nothing to be current with", so an empty peer list here is
		# a box that never heard its neighbour rather than a box that is fine.
		let both = ($FED_NODES | each {|n| fed_status_of $t $n --profile $lane.profile })
		let agreed = ($both | all {|s|
			($s.peers | length) == 1 and ($s.peers | all {|p| (not $p.down) and $p.epoch == $s.epoch })
		})
		$bad = $bad + (fed_check "`talebox status` says whether the replica is current" $agreed
			$"north sees ((($both | get 0).peers | length)) peer\(s\) at epoch ((($both | get 0).epoch)), south ((($both | get 1).peers | length)) at ((($both | get 1).epoch))")

		# **Not asserted here, on purpose:** "exactly one connection per pair"
		# and "neither box refused the other" used to be two log greps in this
		# block. Both are now pinned by `cargo test -p talebox --lib` —
		# `fed::tests::{exactly_one_side_of_a_pair_dials,
		# a_second_connection_to_the_same_peer_is_dropped,
		# the_handshake_refuses_an_unenrolled_key,
		# two_enrolled_nodes_prove_themselves_to_each_other}` — over real
		# sockets, in a second, with the *refusal* asserted rather than the
		# absence of a log line. A needle-in-the-log check on a generic phrase
		# is the thing `docs/testing.md` names as the trap, and a lane that
		# re-proves what `cargo test` already did costs minutes for nothing.
		# What only this lane can say is above and below: two OS processes, two
		# rendered nginx, one wire between them.


		# ── 2. a doc signed on one fences the other ───────────────────
		#
		# Re-signing the doc in force changes nothing about it and bumps the
		# epoch, which is exactly the fence under test: north's own beacon
		# task re-reads the file, hears south on an older epoch, and hands the
		# envelope over. Read back through `doc show` on south — the surface a
		# human would use.
		let was = (fed_epoch $t south --profile $lane.profile)
		# `doc sign` with no `--file`: the doc in force, re-signed — nothing
		# changes and the epoch goes up by one, the fence and nothing but it.
		with-env {TALEBOX_DATA: (fed_home $t north)} { fed_cli $lane.profile doc sign | ignore }
		let want = $was + 1
		let fenced = (fed_until --within (wire_round) {
			(fed_epoch $t south --profile $lane.profile) >= $want
		})
		$bad = $bad + (fed_check "a doc signed at north fences south" $fenced
			$"epoch ($was) → ((fed_epoch $t south --profile $lane.profile)) at south")

		# ── 3. the directory: a key, and the epoch on its own ────────
		#
		# `docs/family_directory.md`'s camping item 1: a caller holding only
		# the root key — no cookie, no session, no prior contact — gets the
		# record from either door. Both boxes answer their own root from the
		# record in force, byte for byte.
		let root = ((fed_body $t north --profile $lane.profile | get root) | str replace "ed25519:" "")
		let want = $was + 1
		let bare = ($FED_NODES | all {|box|
			let node = ($lane.nodes | get $box)
			let got = (fed_req $"($node.door)/f/($root)")
			let mine = (open $"($t)/($box)/pool/fed/doc.json")
			($got.status == 200) and (($got.body | from json) == $mine)
		})
		$bad = $bad + (fed_check "a key alone gets the record with no cookie" $bare
			$"GET /f/($root | str substring 0..7)… at north's and south's doors, no session")

		# …and an *indexed* row is proof a directory accepted a record, not
		# just answered its own root: the own-record fallback is never listed
		# (`docs/family_directory.md`, "Listing is opt-in"), so a row at
		# north's newly signed epoch means north's publisher PUT it and south's
		# store took it. Then south signs the record it now holds — the lane
		# shares the root key on purpose — and the other directory has a
		# publisher's bytes newer than its own record to accept, so both
		# directions are a check and not a promise.
		let reached_south = (fed_until --within (wire_round) {
			let page = (fed_req $"($lane.nodes.south.door)/f/" | get body | from json)
			($page.families | any {|f| $f.key == $root and $f.epoch >= $want })
		})
		with-env {TALEBOX_DATA: (fed_home $t south)} { fed_cli $lane.profile doc sign | ignore }
		let want_south = (fed_epoch $t south --profile $lane.profile)
		let reached_north = (fed_until --within (wire_round) {
			let page = (fed_req $"($lane.nodes.north.door)/f/" | get body | from json)
			($page.families | any {|f| $f.key == $root and $f.epoch >= $want_south })
		})
		$bad = $bad + (fed_check "a new epoch reaches the directory" ($reached_south and $reached_north)
			$"south's index at epoch >= ($want) \(signed at north\), north's at >= ($want_south) \(signed at south\)")

		# ── 4. heads propagate, and a wound-back node is carried ──────
		#
		# Two seals at north, so south has to arrive at 2 rather than replay
		# 1 — the wire offers `latest`, never a history.
		fed_seal $t north $FED_DATASET "north, first" --profile $lane.profile
		fed_seal $t north $FED_DATASET "north, second" --profile $lane.profile
		let propagated = (fed_until --within (wire_round) {
			(fed_high $t south $FED_DATASET) == 2
		})
		$bad = $bad + (fed_check "a head sealed at north reaches south" $propagated
			$"($FED_DATASET) high-water ((fed_high $t south $FED_DATASET)) at south")

		# The rollback: wind north back to seq 1 behind its own back, the way
		# a restored backup would. South must not follow it down (its high-
		# water is a floor, `Heads::accept` refuses anything at or below it),
		# and north must be carried back up by the peer that still has the
		# newer head. Skipped rather than asserted-on-garbage if the head
		# never arrived.
		if $propagated {
			fed_rollback $t north $FED_DATASET 1
			let healed = (fed_until --within (wire_round) {
				(fed_high $t north $FED_DATASET) == 2
			})
			let held = ((fed_high $t south $FED_DATASET) == 2)
			$bad = $bad + (fed_check "south refuses to roll back with north" $held
				$"south still at ((fed_high $t south $FED_DATASET))")
			$bad = $bad + (fed_check "…and carries north forward again" $healed
				$"north back at ((fed_high $t north $FED_DATASET))")
		} else {
			print "  · rollback checks skipped: no head to roll back"
		}

		# ── 5. `/x/{id}` resolves at both doors ───────────────────────
		#
		# Through the *rendered* nginx of each lane, not the binary's socket:
		# `[front].x` is a proxy the renderer writes and the door decides, and
		# a lane that skipped nginx would never catch the two disagreeing.
		#
		# **C4 (`c9129b9b`, 2026-09-12) is what these pin.** Prefix routing
		# and page-level 307s are gone: `/x/{id}` is `web/resolve.rs` asking
		# each local kind's face in turn — chunk's `/page/{id}`, then kurji's
		# `/kurji/{id}` — so an id resolves at whichever door is asked, or is
		# an honest 404; a blob's holder is the only cross-box redirect the
		# door still sends. The check that stood here until 2026-09-22
		# (`south 307s a northern id home`) was written with the lane
		# (`3aa8f69c`) and never met C4: the last complete run was
		# 2026-09-11, the lane was stopped by hand the day C4 landed, and the
		# 307 it asserted was the *old* door's answer.
		#
		# A *real* note, not only a shape: north holds the pen in M1, so the
		# lane mints its one session here — walkthrough 2 re-mints the same
		# owner's — and writes the note at north. North's own door must serve
		# it through `/x/`: a page, no redirect. South answers the same id
		# from its own replica, and for a note that answer is the honest 404
		# in chunk's words — the record's `write = "north"` puts chunk's index
		# in the mailbox lane (`slepau/talebox/src/union.rs`, `lane()`), where
		# only the pen folds its facts, so a member box carries writes *to*
		# the pen rather than holding its notes. A 200 at a foreign door
		# therefore wants a replica this record does not make, and the lane
		# says so rather than faking one; what C4 bought is that south no
		# longer 307s it home, and that is the thing to fail on.
		let session = (fed_session $north.door $FED_USER $FED_PASS)
		let note = "babab_dabab"
		let value = (["# A real lane note" "" "A page for /x/ to find." "" $"id: ($note)"] | str join "\n")
		let wrote = (fed_req $"($north.door)/chunk/chunks" --method PUT --cookie $session
			--json {value: $value})
		$bad = $bad + (fed_check "a real note is born at north" ($wrote.status == 200)
			$"PUT /chunk/chunks → ($wrote.status)")

		let here = (fed_req $"($north.door)/x/($note)" --cookie $session)
		$bad = $bad + (fed_check "north's door serves it through /x/, not a redirect"
			($here.status == 200 and ($here.location | is-empty)
				and ($here.body | str contains "A real lane note"))
			$"($here.status), location '($here.location)', the note's title in the page")

		# `fed_req` never follows a redirect — the whole point is which door
		# answers — so a cross-box 307 shows up here as the opposite of an
		# empty `location`, and each door's status is pinned to the one C4
		# gives it.
		let away = (fed_req $"($south.door)/x/($note)" --cookie $session)
		$bad = $bad + (fed_check "south answers a northern note, never 307s it home"
			($away.status == 404 and ($away.location | is-empty)
				and ($away.body | str contains $note))
			$"($away.status), location '($away.location)' — chunk's own 404 at south")

		# An id of no kind's shape: chunk's ids are `u32` proquints (11
		# characters), kurji's `u64` (23), so `babab` (5) is nobody's and the
		# door's own line is the only honest answer.
		let nobody = (fed_req $"($south.door)/x/babab")
		$bad = $bad + (fed_check "an id no kind knows is the door's own 404"
			($nobody.status == 404 and ($nobody.location | is-empty)
				and ($nobody.body | str trim) == "Nothing here answers to babab.")
			$"($nobody.status) → ($nobody.body | str trim)")

		# The Pi is `mobile` and lists no `at`. Before C4 its prefix was the
		# one id a door would answer itself rather than dial at a box nobody
		# can reach; now that is only the general rule. Chunk answers for the
		# shape it owns, echoing the id in its canonical `_` spelling.
		let pi_name = ($lane.nodes | get $FED_PI_BOX | get name)
		let pi_id = $"($pi_name)-babab"
		let addrless = (fed_req $"($north.door)/x/($pi_id)")
		$bad = $bad + (fed_check "an owner with no address is served here too"
			($addrless.status == 404 and ($addrless.location | is-empty)
				and ($addrless.body | str contains ($pi_id | str replace "-" "_")))
			$"($addrless.status), location '($addrless.location)' — for the Pi's ($pi_id)")

		# ── 6. the address moves, and no epoch carries it ────────────────
		#
		# family.md acceptance 2, the server half: a box whose record address
		# changes is still dialed, because its own reach card is the road. The
		# lane plants a *dead* seed for one box in the record, waits for the
		# dead epoch to land, restarts the dialer alone, and the wire must come
		# back. `should_dial` gives the dialing duty to the box whose name sorts
		# lower (`fed::transport`), so the dead seed goes on the other one — the
		# box the dialer must reach — and the mover never dials: after the
		# restart the card is the one road left.
		#
		# The record is put back afterwards, so the walkthroughs below meet a
		# healthy one.
		let north_dials = (($lane.nodes.north.name) < ($lane.nodes.south.name))
		let mover = (if $north_dials { "south" } else { "north" })
		let dialer = (if $north_dials { "north" } else { "south" })
		let mover_name = ($lane.nodes | get $mover | get name)
		let dialer_name = ($lane.nodes | get $dialer | get name)
		let mover_key = ((fed_body $t $mover --profile $lane.profile | get boxes | get $mover_name | get key) | str replace "ed25519:" "")
		# The card riding the wire right now, on the dialer's disk.
		let heard = (fed_until --within (wire_round) {
			$"($t)/($dialer)/pool/fed/reach/($mover_key).json" | path exists
		})
		$bad = $bad + (fed_check $"($dialer) heard ($mover)'s reach card" $heard
			$"($dialer) holds a card for ($mover_name), whose record seed is about to die")

		let dead_file = $"($t)/ceremony/address-dead.toml"
		let live = (fed_body $t $dialer --profile $lane.profile)
		let live_at = ($live | get boxes | get $mover_name | get at)
		let dead = ($live | merge {boxes: ($live.boxes | merge {($mover_name): ($live.boxes | get $mover_name | update at ["http://127.0.0.1:1"])})})
		$dead | to toml | save --force $dead_file
		with-env {TALEBOX_DATA: (fed_home $t $dialer)} { fed_cli $lane.profile doc sign "--file" $dead_file | ignore }
		let dead_epoch = (fed_epoch $t $dialer --profile $lane.profile)
		let delivered = (fed_until --within (wire_round) {
			(fed_epoch $t $mover --profile $lane.profile) >= $dead_epoch
		})
		# Only the dialer re-dials: restart it, and the wire must come back
		# through the card, because the record's seed for the mover is dead.
		#
		# The wait for that used to be a `sleep 30sec`, on the grounds that both
		# logs still hold the beacons from before the restart, so a fresh one —
		# within a 20s beacon — only means "the wire is up" once those are older
		# than it. That is a question for the logs, not for the clock: a beacon
		# heard *since* the restart cannot be one of those, which is
		# `silent_secs < since` — a beacon that predates the restart is always
		# older than the restart is (docs/testing.md: deadlines are polls, not
		# sleeps).
		mut reformed = false
		if $delivered {
			fed box down $dialer --dir $t
			fed box up $dialer --dir $t
			let restarted = (date now)
			$reformed = (fed_until --within (wire_round) {
				let since = (((date now) - $restarted) / 1sec | into int)
				let heard = {|p|
					let s = ($p | get -o silent_secs)
					$s != null and $s < 25 and $s < $since
				}
				let seen = (fed_peer $t $dialer $mover_name --profile $lane.profile)
				let home = (fed_peer $t $mover $dialer_name --profile $lane.profile)
				(do $heard $seen) and (do $heard $home)
			})
		}
		$bad = $bad + (fed_check "the address moves with no new epoch" $reformed
			$"($mover) seed dead at epoch ($dead_epoch); the wire re-formed through ($dialer)'s card")

		# Put the real address back — the same body at the next epoch, so
		# nothing below meets the dead seed. `doc sign` reads the record in
		# force, not a stale copy, so the edit starts from what is there now.
		let back = (fed_body $t $dialer --profile $lane.profile)
		let back_body = ($back | merge {boxes: ($back.boxes | merge {($mover_name): ($back.boxes | get $mover_name | update at $live_at)})})
		let back_file = $"($t)/ceremony/address-back.toml"
		$back_body | to toml | save --force $back_file
		with-env {TALEBOX_DATA: (fed_home $t $dialer)} { fed_cli $lane.profile doc sign "--file" $back_file | ignore }
		let restored = (fed_until --within (wire_round) {
			(fed_epoch $t $mover --profile $lane.profile) > $dead_epoch
		})
		$bad = $bad + (fed_check "the record is put back after the move" $restored
			$"epoch ((fed_epoch $t $mover --profile $lane.profile)) at ($mover)")

		# `if`, never `return`: a `return` inside this `try` returns from `test
		# fed` itself, skipping the teardown below and leaving two boxes and two
		# nginxes holding the lane's ports. Learned the hard way.
		if $m1 {
			print ""
			print "  · walkthroughs 1-5 skipped \(--m1\)"
		} else {
			# The dataset the walkthroughs move a pen on: chunk's own, bare, and
			# the record's `[datasets.chunk] write` line is what gives it a pen.
			let pen = $FED_PEN
			$bad = $bad + (fed_walk_1 $lane $pen)
			$bad = $bad + (fed_walk_3 $lane)
			# 2 takes north down and 4 needs it down, in that order, so north
			# dies exactly once in a run.
			$bad = $bad + (fed_walk_2 $lane)
			$bad = $bad + (fed_walk_4 $lane $pen)
			# 5 last: it needs north back up (4 restarts it), the pen home (4 hands
			# it back) and `FED_USER` already registered at north (2 minted it — a
			# register of its own would take the super-admin slot 2 depends on).
			$bad = $bad + (fed_walk_5 $lane $pen)
		}

		$bad
	} {|| fed down --dir $t } --logs $"($t)/north/logs/ and ($t)/south/logs/"
}

# The pool readers below all ride fed.nu's `fed_pool_addresses`, so the
# `pool/blobs/**/*` layout lives once (docs/dedup_2026-08-30.md 2.5).

# How many blobs a box's pool holds. Reported by walkthrough 1's pending leg,
# so the number is visible long before anything asserts on it.
def fed_blobs [t: string, node: string]: nothing -> int {
	fed_pool_addresses $t $node | length
}

# Does this box hold this exact blob? Asked of the *other* box's address,
# this is the whole question M2 exists to answer.
def fed_holds [t: string, node: string, address: string]: nothing -> bool {
	if ($address | is-empty) { return false }
	$address in (fed_pool_addresses $t $node)
}

# What `to` is missing of what `from` holds. Empty is the whole of M2: two
# households, `blobs = 2`, so neither box may hold a blob the other doesn't.
# Asked rather than counted, because two equal counts can still be two
# disjoint pools — which is exactly the state this lane was in before the
# seal learned to rank over the doc.
def fed_missing [t: string, from: string, to: string]: nothing -> list<string> {
	let theirs = (fed_pool_addresses $t $to)
	fed_pool_addresses $t $from | where {|a| $a not-in $theirs }
}

# A write at one door, the way a client that isn't logged in sends one. The
# fence sits *outside* chunk's `auth_required` layer on purpose (a node that
# lost the pen must refuse the write before it cares who is asking), so the
# difference between 409 and 403 here is the whole fence, with no session
# needed to see it.
def fed_write [door: string]: nothing -> record {
	fed_req $"($door)/chunk/chunks" --method PUT --json {}
}

# A read at one door. Anonymous is a 403 from auth; the point of asking is
# that it is never a 409, because a fenced node still serves reads.
def fed_read [door: string, --cookie: string = ""]: nothing -> record {
	if ($cookie | is-empty) {
		fed_req $"($door)/chunk/search/probe"
	} else {
		fed_req $"($door)/chunk/search/probe" --cookie $cookie
	}
}

# ── the plan's failure walkthroughs ─────────────────────────────
#
# docs/talebox_plan.md, "## Failure walkthroughs", one function each, in the
# order the lane runs them rather than the order they are numbered: 1 and 3
# want both boxes up, 2 kills north and 4 needs it dead, so north dies once
# per run and comes back once — and 5 wants everything the other four leave
# behind, so it goes last and raises the third box itself.

# **1. Any disk dies.** The pool heals to K from surviving holders on its
# own; if the node owned datasets, a human flips owners and the standby
# serves. Lost: nothing durable-acked.
def fed_walk_1 [lane: record, pen: string]: nothing -> int {
	let t = $lane.dir
	let north = $lane.nodes.north
	let south = $lane.nodes.south
	print ""
	print "[fed] walkthrough 1 — any disk dies:"
	mut bad = 0

	# The plane the heal would move bytes over, through the *rendered* nginx
	# of each lane rather than the binary's own socket. That is the whole
	# point: a box advertising an nginx address answered every blob pull with
	# a 404 until `scripts/nginx.nu` learned to proxy these three, and a box
	# advertising its own [web].port never did — same binary, same doc,
	# different door.
	for label in $FED_NODES {
		let door = ($lane.nodes | get $label | get door)
		let holds = (fed_req $"($door)/pool/holds/babab")
		let claim = (fed_req $"($door)/pool/claim" --method POST --json {address: "", dataset: "", from: []})
		$bad = $bad + (fed_check $"($label)'s door hands the census and the claim to the node"
			($holds.status == 401 and $claim.status == 401)
			$"holds ($holds.status), claim ($claim.status) — 401 is the plane answering, 404 is nginx")
		# An address the box really holds: an unheld one is a 404 before anybody
		# is asked who they are, which is indistinguishable from a missing route.
		let address = (fed_blob_address $t $label)
		let blob = (fed_req $"($door)/pool/blob/($address)")
		$bad = $bad + (fed_check $"($label) serves the blob plane and refuses an unsigned pull"
			($blob.status == 401)
			$"($blob.status) for ($address | str substring 0..11)…")
	}

	# The flip. Run at north, where the pen is: `checkout` delivers the new
	# doc to the box *losing* the pen, and when that box is this one, accepting
	# the doc here is the delivery — no socket, no partition to survive.
	let was = (fed_epoch $t north --profile $lane.profile)
	let flip = (fed_checkout $t north $pen $south.name --profile $lane.profile)
	let owner = (fed_owner $t north $pen --profile $lane.profile)
	let now = (fed_epoch $t north --profile $lane.profile)
	$bad = $bad + (fed_check "a human flips the owner, and it costs exactly one epoch"
		($flip.ok and $owner == $south.name and $now == $was + 1)
		$"'($pen)' → ($owner), epoch ($was) → ($now)")

	# The fence lands without a restart, but not instantly: the ceremony was a
	# separate process writing a file, and the running box re-reads it on its
	# own beacon tick.
	let corpse = (fed_until --within (wire_round) { (fed_write $north.door).status == 409 })
	let refusal = (fed_write $north.door)
	$bad = $bad + (fed_check "the box that lost the pen refuses writes, and says where it went"
		($corpse and ($refusal.body | str contains $south.name))
		$"($refusal.status) ($refusal.body)")
	let read = (fed_read $north.door)
	$bad = $bad + (fed_check "…and still serves reads, because it still holds the replica"
		($read.status != 409) $"($read.status)")
	# Since every box's chunk is the same bare `chunk` record, south's door
	# accepts only once the new record has reached it — so this waits for the
	# wire exactly as the fence above did, rather than snapshotting a race.
	let standby = (fed_until --within (wire_round) { (fed_write $south.door).status != 409 })
	$bad = $bad + (fed_check "the standby takes the write instead" $standby
		$"((fed_write $south.door).status) at south")

	let told = (fed_until --within (wire_round) {
		(fed_owner $t south $pen --profile $lane.profile) == $south.name
	})
	$bad = $bad + (fed_check "the other household learns the flip on the wire" $told
		$"south says '($pen)' is ((fed_owner $t south $pen --profile $lane.profile))'s")

	# And back, so the lane ends where it started. Run at south for the same
	# reason the outbound leg ran at north: south is the box losing the pen
	# now, and when the old owner is this box, accepting the record here is
	# the delivery — no peer to dial, no partition to survive.
	let back = (fed_checkout $t south $pen $north.name --profile $lane.profile)
	let restored = (fed_until --within (wire_round) { (fed_write $north.door).status != 409 })
	$bad = $bad + (fed_check "the pen returns, and the original owner writes again"
		($back.ok and $restored and (fed_owner $t north $pen --profile $lane.profile) == $north.name)
		$"'($pen)' back with ((fed_owner $t north $pen --profile $lane.profile))")

	# **M2's acceptance sentence**: a blob sealed at north appears at south
	# per policy, without a human. `[dataset_defaults]` in the join body asks
	# for `blobs = 2` counted in households, and the two boxes are two
	# households — so every blob either side seals belongs on both.
	#
	# Nobody copies it over the wire: the seal's `ensure_durable` ranks the
	# manifest over the doc's `placement_nodes()`, finds it short, and the
	# `Placer` pushes a *claim* to the other box, which pulls the bytes over
	# the node-key-authenticated HTTP plane asserted above and re-derives the
	# address before it writes them. `heal.rs` runs the same census on a
	# cadence for anything the seal missed — the lane turns both down to
	# seconds (`TALEBOX_HEAL_*` in fed.nu) so a pass lands inside a test.
	let replicated = (fed_until --within (wire_round) {
		(fed_missing $t north south | is-empty)
	})
	let short = (fed_missing $t north south)
	$bad = $bad + (fed_check "every blob sealed at north is at south too, with no human"
		$replicated
		$"north (fed_blobs $t north), south (fed_blobs $t south) blob\(s\); ($short | length) still only at north")

	# And the other direction, which is what proves it is the *policy* doing
	# this rather than one box being special: north holds the pen and the root
	# key, south holds neither, and durability is indifferent to both.
	let back = (fed_until --within (wire_round) {
		(fed_missing $t south north | is-empty)
	})
	$bad + (fed_check "…and every blob sealed at south is at north" $back
		$"((fed_missing $t south north | length)) still only at south — the pen and the root key have no say in durability")
}

# **3. The inter-household link drops.** Authorship untouched — each side
# writes a dataset only its own `write` names, on its own LAN. No split
# brain, only staleness.
def fed_walk_3 [lane: record]: nothing -> int {
	let t = $lane.dir
	let north = $lane.nodes.north
	let south = $lane.nodes.south
	let mine = $"($FED_PARTED)_($north.name)"
	let theirs = $"($FED_PARTED)_($south.name)"
	print ""
	print "[fed] walkthrough 3 — the inter-household link drops:"
	mut bad = 0

	# North's nginx and nothing else: the doc advertises north's *door*, so
	# this is the only thing between south's dialer and north's `/fed/stream`.
	# Both boxes stay up throughout, which is what makes it a link drop.
	fed link down north --dir $t
	$bad = $bad + (fed_check "both households keep serving their own LAN"
		((fed_alive north) and (fed_alive south) and (fed_door_answers south))
		$"north's box on :($north.ports.web), south's whole door on :($south.ports.nginx)")

	fed_seal $t north $mine "north, while parted" --profile $lane.profile
	fed_seal $t south $theirs "south, while parted" --profile $lane.profile
	$bad = $bad + (fed_check "authorship is untouched: each side writes its own dataset"
		((fed_high $t north $mine) == 1 and (fed_high $t south $theirs) == 1)
		$"($mine) at ((fed_high $t north $mine)), ($theirs) at ((fed_high $t south $theirs))")

	# One beacon and a bit — the window the 25s sleep that stood here used to
	# guess at, asked of the wire this time. What follows reads the two sides'
	# heads, so it waits for them to have crossed and then reads whatever they
	# settled at; the *assertion* is the `drained` check below, on the far side
	# of `fed link up`, and it is the one that goes red if the crossing never
	# happens (docs/testing.md: deadlines are polls, not sleeps).
	fed_until --within 30sec {
		(fed_high $t south $mine) == 1 and (fed_high $t north $theirs) == 1
	} | ignore
	$bad = $bad + (fed_pending "neither box touches the other's while parted"
		$"`fed link down` stops one household's nginx, which only stops the *other*
      side from dialing in. Since FED-11 both boxes record addresses, so north
      still dials out to south's door \(which this walkthrough deliberately keeps
      up\), and a wire carries both ways once it is established — so each side
      legitimately learns the other's seal and the assertion reads
      ((fed_high $t south $mine)) and ((fed_high $t north $theirs)) rather than 0 and 0.
      That is the node behaving correctly; it is the lane that no longer creates
      the partition it names. Unblocked by cutting the path itself rather than
      one door — the weather shim \(`fed up --weather`, `fed link weather`\) already
      degrades both planes of one inter-household path, which is the mechanism
      this wants. Latent since FED-11: Phase 4's gate ran `--m1`, which skips
      the walkthroughs.")

	fed link up north --dir $t
	let drained = (fed_until --within (wire_round) {
		(fed_high $t south $mine) == 1 and (fed_high $t north $theirs) == 1
	})
	$bad = $bad + (fed_check "it was only staleness: both sides converge on reconnect" $drained
		$"south now ((fed_high $t south $mine)), north ((fed_high $t north $theirs))")

	$bad + (fed_pending "foreign shared writes stage while the link is down and drain on reunion"
		"shared-stage mode only takes a *journaled* write \(`common::stage::Ask.journaled`
      — a write with no client-minted op id cannot be replayed idempotently, so
      it is fenced exactly as before\), and the only door that carries one is
      chunk's socket. This lane speaks HTTP and holds no journal, so it can see
      the fence and not the third answer. Driving it wants the headless client
      `test e2e` already builds, pointed at a box booted with TALEBOX_STAGE=1.")
}

# **2. The auth node dies.** Every session keeps working everywhere up to its
# token's TTL — verification is local. No fresh logins until the recovery
# ceremony. Leaves north **down**, because walkthrough 4 needs a corpse.
def fed_walk_2 [lane: record]: nothing -> int {
	let t = $lane.dir
	let north = $lane.nodes.north
	let south = $lane.nodes.south
	print ""
	print "[fed] walkthrough 2 — the auth node dies:"
	mut bad = 0

	# Minted at north, which is the box about to die. The first user on an
	# empty box becomes its super admin, so this is the box's owner logging in.
	let session = (fed_session $north.door $FED_USER $FED_PASS)
	$bad = $bad + (fed_check "a session is minted at north" ($session | is-not-empty)
		$"($FED_USER) at ($north.door)")

	# The other household never heard of this user — its auth DB is its own —
	# and serves the request anyway, because the family's `public.k`
	# (`<home>/public.k`) verifies the token offline. The anonymous 403 beside
	# it is what makes the 200 mean "the token was read" rather than "this door
	# lets everybody in".
	let anon = (fed_read $south.door)
	let away = (fed_read $south.door --cookie $session)
	$bad = $bad + (fed_check "…and verifies at the other household: verification is local"
		($anon.status == 403 and $away.status == 200)
		$"anonymous ($anon.status), with the token ($away.status)")

	fed box down north --dir $t
	let after = (fed_read $south.door --cookie $session)
	$bad = $bad + (fed_check "the session keeps working after the minting box is gone"
		($after.status == 200) $"($after.status) at south with north down")

	let login = (fed_req $"($north.door)/login?admin=true" --method POST
		--json {user: $FED_USER, pass: $FED_PASS})
	$bad = $bad + (fed_check "but there are no fresh logins until somebody recovers auth"
		($login.status != 200) $"($login.status) from north's door — the door is up, the box isn't")

	$bad + (fed_pending "the deadline: that same session stops working at its token's TTL"
		"the TTL is the site's `max_age`, a day for the Default site auth writes on
      first register, and a lane cannot wait a day or move the clock of a box
      it did not start with a faked one. `auth`'s own tests pin expiry; what is
      federation-specific here — that the *other* household honours it — wants
      a mintable short-TTL site, which is an auth-side change and not a
      scripts-side one.")
}

# **4. A dead owner returns after failover.** Sees the higher epoch, fences,
# demotes — then becomes a stage whose divergent tail replays as a journal
# against the new owner. Starts with north **down** (walkthrough 2 left it
# that way) and puts everything back.
def fed_walk_4 [lane: record, pen: string]: nothing -> int {
	let t = $lane.dir
	let north = $lane.nodes.north
	let south = $lane.nodes.south
	print ""
	print "[fed] walkthrough 4 — a dead owner returns after failover:"
	mut bad = 0

	let was = (fed_epoch $t south --profile $lane.profile)

	# The rehearsal first, because an epoch is spent the moment it is minted:
	# `--dry-run` asks the same question and signs nothing.
	let dry = (fed_checkout $t south $pen $south.name --dry-run --profile $lane.profile)
	$bad = $bad + (fed_check "a dry run says what the flip would do and mints no epoch"
		($dry.ok and (fed_epoch $t south --profile $lane.profile) == $was)
		$"still epoch ((fed_epoch $t south --profile $lane.profile))")

	# The refusal. North is dead and south cannot fence it, so the ceremony
	# declines rather than putting two pens on one page — and, crucially,
	# leaves the doc in force exactly as it was.
	let refused = (fed_checkout $t south $pen $south.name --profile $lane.profile)
	$bad = $bad + (fed_check "a flip it cannot fence is refused, and nothing is signed"
		((not $refused.ok) and (fed_epoch $t south --profile $lane.profile) == $was)
		$"refused, epoch still ((fed_epoch $t south --profile $lane.profile))")

	let attested = (fed_checkout $t south $pen $south.name --dead --profile $lane.profile)
	let owner = (fed_owner $t south $pen --profile $lane.profile)
	$bad = $bad + (fed_check "…and only a human attesting death moves the pen"
		($attested.ok and $owner == $south.name and (fed_epoch $t south --profile $lane.profile) == $was + 1)
		$"'($pen)' → ($owner) at epoch ((fed_epoch $t south --profile $lane.profile))")
	# The write waits for the doc to reach south's running services: the
	# signature is on disk the moment `checkout` returns, but the node applies
	# it on its next watch tick — walkthrough 5 waits for the Pi the same way.
	let served = (fed_until --within (wire_round) { (fed_write $south.door).status != 409 })
	let standby = (fed_write $south.door)
	$bad = $bad + (fed_check "the replacement serves the dataset it now owns"
		$served $"($standby.status) at south")

	# The corpse walks back in. Its own doc on disk is a whole epoch behind;
	# it learns better from the peer that holds the newer one.
	let demotions = (fed_log_count $t north "has lost the pen")
	fed box up north --dir $t
	let fenced = (fed_until --within (wire_round) { (fed_write $north.door).status == 409 })
	let refusal = (fed_write $north.door)
	$bad = $bad + (fed_check "the corpse returns, sees the higher epoch and fences itself"
		($fenced and ($refusal.body | str contains $south.name))
		$"($refusal.status) ($refusal.body)")
	$bad = $bad + (fed_check "…and demotes: it is a client of the new owner from here on"
		((fed_log_count $t north "has lost the pen") > $demotions)
		$"($pen) → ($south.name), on doc receipt")

	# Hand it back, so a second run of this lane starts where the first did.
	fed_checkout $t south $pen $north.name --profile $lane.profile | ignore

	$bad + (fed_pending "the divergent tail replays as fast-forwards or conflict copies"
		"the trigger is real and fires above; the *tail* is not. A node's own
      accepted writes go into its service's DB and are journaled nowhere a
      demotion can read them, so `fed::Node::replay_owed` finds no
      `<pool>/demote/<owner>/` and reports 0/0/0 — which it says out loud in
      the log rather than dressing up as \"nothing was lost\". Reconstructing
      the tail from sealed snapshots past the new owner's last head is named
      in that function and is not built — kept degraded, re-ratified
      2026-09-07: a flip now takes force only once the old owner confirmed
      the doc, so the only tail left is what it accepted before the doc
      reached it at all.")
}

# **5. The camping trip** — docs/talebox_plan.md's worked example, and the one
# it calls the design's acid test. Raises the third box, pins home's dataset
# onto it, drives it out of range, brings it back, and then elects the prevent
# posture instead.
#
# Runs last and leaves the lane as it found it, except for the pin — which
# stays, because the Pi is still pinned.
def fed_walk_5 [lane: record, pen: string]: nothing -> int {
	let t = $lane.dir
	let north = $lane.nodes.north
	let south = $lane.nodes.south
	let pi = ($lane.nodes | get $FED_PI_BOX)
	print ""
	print "[fed] walkthrough 5 — the camping trip:"
	mut bad = 0

	# Walkthrough 4 handed the pen back at south and did not wait for the doc to
	# reach north. Settle first: an assertion that read "south" here would be
	# reporting 4's timing as 5's failure.
	fed_until --within (wire_round) {
		(fed_owner $t north $pen --profile $lane.profile) == $north.name
	} | ignore

	# ── before: the Pi is a box on the family's LAN ────────────────
	#
	# Enrolled since epoch 2 with a key `doc init` minted for it (fed.nu's `fed
	# join`); only the process starts here. It has no `at`, so it dials both
	# households and neither dials it, and its door is the node binary's own — a
	# Pi in a glovebox is the box config/routes.toml means when it says a family
	# node needs no nginx.
	fed pi up --dir $t
	let wired = (fed_until --within (wire_round) {
		(fed_peer $t $FED_PI_BOX $north.name --profile $lane.profile) != null
	})
	$bad = $bad + (fed_check "the Pi comes up in a third household and dials home"
		($wired and (fed_alive $FED_PI_BOX))
		$"($pi.name) on ($pi.door), household ($pi.household)")

	# ── the pin: a placement line, and nothing else ───────────────
	#
	# `BoxEntry.pin` and emphatically not a `[datasets.*]` write line. That
	# distinction is the whole of "no ceremony": `fed::pens_moved` compares
	# `Doc::owner_of` before and after, so a pin moves nothing there — no box is
	# fenced, no box demotes, no socket is dropped. Written as an ownership
	# exception instead it would hand north's history to a box that is about to
	# drive away, which is the one thing a pin must never be able to do.
	let demotions = ($FED_BOXES | each {|b| fed_log_count $t $b "has lost the pen" } | math sum)
	let pinned = (fed_pin $t north $pi.name $pen --profile $lane.profile)
	let pins = (fed_pins $t north $pi.name --profile $lane.profile)
	let pinned_names = ($pins | str join ", ")
	$bad = $bad + (fed_check "the pin is one placement line on the Pi's box entry"
		($pinned.ok and ($pins | any {|p| $p == $pen }))
		$"($pi.name) pins ($pins | length): ($pinned_names)")

	# …and it travels like any other doc, which is what makes it *placement* and
	# not local config: the campsite learns what it is holding from the family.
	let arrived = (fed_until --within (wire_round) {
		((fed_pins $t $FED_PI_BOX $pi.name --profile $lane.profile) | is-not-empty)
	})
	$bad = $bad + (fed_check "…and reaches the Pi on the wire, not by hand" $arrived
		$"the campsite reads ((fed_pins $t $FED_PI_BOX $pi.name --profile $lane.profile) | length) pin\(s\)")
	$bad = $bad + (fed_check "…and moves no pen: nobody is fenced, nobody demotes"
		((fed_owner $t north $pen --profile $lane.profile) == $north.name
			and (fed_owner $t $FED_PI_BOX $pen --profile $lane.profile) == $north.name
			and ($FED_BOXES | each {|b| fed_log_count $t $b "has lost the pen" } | math sum) == $demotions)
		$"'($pen)' is still ($north.name)'s at every box; ($demotions) demotion\(s\), unchanged")

	$bad = $bad + (fed_pending "a pin lands without spending an epoch"
		"there is no pin verb. `DocCmd` in slepau/talebox/src/doc.rs is
      show/init/sign/push/checkout, so the only way to write a `BoxEntry.pin`
      is `doc sign --file`, and `Fed::sign` is the one thing that bumps an
      epoch — the lane spends one and asserts what a pin must *not* do instead.
      Re-signing at the same epoch is not the fix: a peer only accepts a doc
      strictly newer than the one it holds, so a placement change that costs no
      fence needs either a `DocCmd::Pin` that is explicitly not a fence, or a
      separately signed placement side-file the epoch comparison ignores.")

	let closure = (fed_pin_closure $t $FED_PI_BOX north)
	$bad = $bad + (fed_pending "the Pi's pin closure completes before the car leaves"
		$"nothing in the tree *reads* `BoxEntry.pin`. `heal::Plan::of` skips a
      `mobile` box by name \(*pins hold, never count* — asserted below\), and no
      planner walks a dataset's references out to the media they embed, so
      there is no closure to complete and no progress to report. The Pi holds
      ($closure.held) of the ($closure.wanted) addresses north's pool has.
      Reachable the day a pin planner exists — the screen the plan calls
      \"progress = closure completeness\" — and it has to report its own
      progress rather than be counted from outside, because a manifest is a
      sealed blob nothing here can walk.")

	# **Pins hold, never count.** `Doc::placement_nodes` filters `is_mobile`, so
	# the campsite is a third household that can never satisfy a copy: `blobs =
	# 2` still means north and south. Asked of the report a human reads before
	# signing, and of the Pi's own log — `heal::Plan::of` refuses to run a census
	# from a box whose copies don't count, because one that did would read the
	# entire pool as short, four times a day, forever.
	let report = (fed_show $t north --profile $lane.profile)
	# A wait, not a snapshot. The refusal is logged by the campsite's *heal*
	# pass, and the first of those lands one `TALEBOX_HEAL_SECS` after that
	# box boots — so reading the log the moment the walkthrough gets here
	# races a tick that has not happened yet, and reads 0 from a box that is
	# about to do exactly the right thing.
	fed_until --within (wire_round) {
		(fed_log_count $t $FED_PI_BOX "Pins hold") > 0
	} | ignore
	let refused_census = (fed_log_count $t $FED_PI_BOX "Pins hold")
	$bad = $bad + (fed_check "the Pi is mobile: pins hold, never count"
		(($report | str contains "mobile: pins hold, never counts") and $refused_census > 0)
		$"`doc show` says so; the campsite declined the census ($refused_census) time\(s\)")
	# …so K is still decided by the two counted households. A third household
	# holding nothing must not read as a satisfied copy, and the two that are
	# counted must not read as short because of it. A wait, not a snapshot: the
	# four walkthroughs above sealed and registered, and those blobs spread on
	# `TALEBOX_HEAL_SECS`.
	let in_step = (fed_until --within (wire_round) {
		((fed_missing $t north south | is-empty) and (fed_missing $t south north | is-empty))
	})
	$bad = $bad + (fed_check "…so K stays a question about north and south only" $in_step
		$"north/south in step; the campsite holds ($closure.held)")

	# ── the posture, from the box's own mouth ────────────────────
	#
	# Both lines, not either: `Stage::from_env` shouts when the switch is on, and
	# chunk's `serve::staging` names the journal it opened — and a stage whose
	# journal *won't* open turns itself back off, so the first line alone would
	# pass on a box that is not a stage at all.
	let elected = (fed_log_count $t $FED_PI_BOX "SHARED STAGE")
	let journaled = (fed_log_count $t $FED_PI_BOX "Shared stage: writes for owners")
	$bad = $bad + (fed_check "the campsite box is the shared stage, with a journal open"
		($elected > 0 and $journaled > 0 and ((fed_stage_dir $t $FED_PI_BOX) | path exists))
		$"journal at (fed_stage_dir $t $FED_PI_BOX), holding ((fed_journal_depth $t $FED_PI_BOX)) write\(s\)")
	# And neither household is one. `Heads::stage` would give them `Pen::Stage`,
	# and a box that may only sign heads for what it owns cannot seal its own
	# first snapshot — that is an outage, not a fence.
	let homes = ($FED_NODES | each {|n| fed_log_count $t $n "SHARED STAGE" } | math sum)
	$bad = $bad + (fed_check "…and neither household is" ($homes == 0)
		$"($homes) at north+south")

	# ── at the campsite: no WAN ────────────────────────────────
	#
	# The phone's token is minted before the car leaves, at home, which is the
	# only place it can be. Both households' doors then go: the Pi lists no
	# `at`, so it is the side that dials, and it dials whichever box has one —
	# dropping one door would leave it talking to the other.
	let session = (fed_session $north.door $FED_USER $FED_PASS)
	for box in $FED_NODES { fed link down $box --dir $t }
	$bad = $bad + (fed_check "the campsite keeps its own door with home unreachable"
		((fed_alive $FED_PI_BOX) and (not (fed_door_answers north)) and (not (fed_door_answers south)))
		$"the Pi on :($pi.ports.web), north and south dark")

	# **Verification is local.** The Pi's auth DB never heard of this user and
	# there is no auth to ask; the family's `public.k` is in every box's home,
	# so the token reads. The anonymous 403 beside it is what makes the 200
	# mean "the token was verified" rather than "this door lets everybody in".
	let anon = (fed_read $pi.door)
	let camper = (fed_read $pi.door --cookie $session)
	$bad = $bad + (fed_check "a token minted at home verifies at the campsite, offline"
		($anon.status == 403 and $camper.status == 200)
		$"anonymous ($anon.status), with home's token ($camper.status)")
	# The other half of "offline", and the honest limit of it: reading a token is
	# local, minting one is not — same shape as walkthrough 2's deadline.
	let fresh = (fed_req $"($pi.door)/login?admin=true" --method POST
		--json {user: $FED_USER, pass: $FED_PASS})
	$bad = $bad + (fed_check "…and the campsite mints nothing: there is no auth to reach"
		($fresh.status != 200) $"($fresh.status) at the Pi's door")
	# The Pi lists no `at`, so `web.rs` resolves one of its ids here instead of
	# 307ing it at a box nobody can dial. A *northern* id is still a 307 for the
	# first two minutes of any partition — see the pending below.
	$bad = $bad + (fed_check "…and serves the campsite's own ids while home is dark"
		(fed_serves $pi.door $"($pi.name)-babab" --cookie $session)
		$"/x/($pi.name)-babab at ($pi.door)")

	# **Staged is not owned.** An HTTP `PUT /chunks` carries no client-minted op
	# id, and `common::stage::Ask.journaled` is a *condition* of staging — so the
	# door that cannot journal is refused exactly as a plain replica's is, and
	# told where the pen went. Same claim as `common::stage::tests::
	# the_doors_that_cannot_journal_are_unchanged`, one layer up.
	let plain = (fed_write $pi.door)
	$bad = $bad + (fed_check "an un-journaled write at the stage is fenced, and names home"
		($plain.status == 409 and ($plain.body | str contains $north.name))
		$"($plain.status) ($plain.body)")
	# …and whatever it holds, it never claims: the doc at the campsite still says
	# north, and `pool::head::Pen::Stage` refuses this box's own signature on
	# somebody else's history, so its high-water for the pen only ever moves by
	# replication. A stage that signed one head would be a second author of a
	# single-writer dataset, and no later reconciliation could undo it.
	let claimed = (fed_owner $t $FED_PI_BOX $pen --profile $lane.profile)
	$bad = $bad + (fed_check "the stage never claims the pen it holds writes for"
		($claimed == $north.name) $"the campsite says '($pen)' is ($claimed)'s")

	$bad = $bad + (fed_pending "a client-minted id serializes at the Pi's journal, and a second camper reads it back"
		$"two blockers, both real. \(1\) Only chunk's **socket** carries `op`/`base`
      \(`client::proto`'s journaled write\), and `Ask.journaled` gates staging, so
      HTTP can only ever see the fence asserted above — this lane holds no
      websocket client. `test e2e` already builds one \(`cargo build -p client
      --features conn --bin client_headless`\); two of them on
      ($pi.door)/chunk/stream with home's cookie is what this leg wants.
      \(2\) `Ask.owner_reachable` has to be false too, and that is
      `vreji::fed::PEER_DOWN_SECS` — a hard 120s with no env knob — so for the
      first two minutes of any partition the Pi reads home as up and fences on
      purpose \(`fed::Node`'s `Reach` impl explains why un-polled must mean
      reachable\). `wire_round` is 90s. The same 120s is why a *northern* id at
      the campsite is still a 307 above.")
	$bad = $bad + (fed_pending "editing home-owned history is acked provisional and badged"
		"`OpOutcome.staged` \(true, with **no** sequence\) and the badge set both ride
      the socket reply out of `chunk::socket::write_journaled`, which is the
      client the leg above is missing. Pinned today one layer down, by
      `chunk::socket::tests::a_staged_write_is_acked_provisional_never_durable`
      and `…_is_held_for_the_drive_home`; what only this lane could add is that
      a *second* camper's read of the same box carries the badge too.")

	# ── the drive home ──────────────────────────────────────
	#
	# Home writes its own history while the car is away, so there is something to
	# catch up *to*. This is the half of "journals drain" the plan calls
	# replication catch-up rather than reconciliation, and the half that has a
	# wire behind it: the head is signed by the owner and the stage accepts it
	# like any other holder.
	fed_seal $t north $pen "home, while the car is away" --profile $lane.profile
	let home_high = (fed_high $t north $pen)
	$bad = $bad + (fed_check "the campsite is behind home while parted, not wrong about it"
		((fed_high $t $FED_PI_BOX $pen) < $home_high)
		$"the Pi at ((fed_high $t $FED_PI_BOX $pen)), home at ($home_high), journal ((fed_journal_depth $t $FED_PI_BOX))")

	for box in $FED_NODES { fed link up $box --dir $t }
	let caught = (fed_until --within (wire_round) {
		(fed_high $t $FED_PI_BOX $pen) >= $home_high
	})
	$bad = $bad + (fed_check "coming home moves the high-water: catch-up, not reconciliation"
		$caught
		$"the Pi now at ((fed_high $t $FED_PI_BOX $pen)), home at ($home_high)")

	$bad = $bad + (fed_pending "the conflict-copy count the plan predicts: zero on a fast-forward, exactly one named copy on a moved base"
		"the drain *trigger* is real — `fed::Node::drain_stages` fires when a peer
      leaves the down set — but with an empty journal it plans nothing, and a
      0/0/0 asserted here would read as \"a fast-forward happened\" when what
      happened is that nothing was ever staged. Staging a write needs a
      client-minted op id, and the only door carrying one is chunk's socket,
      which this lane doesn't speak. Both halves behind the count are built:
      the writes leave in `talebox::union::deliver_held`, and canon is
      `talebox::canon` — the owner's newest head, reassembled here — so a run
      the owner will take cleanly is forecast as a fast-forward and only a
      moved base is a copy. The counts themselves are pinned at the mechanism,
      in `common::stage::tests::a_note_home_moved_lands_beside_it_never_on_it`,
      `…forty_edits_to_one_note_are_one_write_home` and
      `talebox::canon::tests::a_matching_base_fast_forwards_and_a_forked_one_is_still_a_copy`.")

	# ── a summer at the cabin: the prevent posture ────────────────
	#
	# Weeks of conflict copies would grate, so move the pen instead — knowingly,
	# by ceremony, while the two boxes can still see each other. Run at north
	# because north is the box *losing* the pen and `checkout` delivers to that
	# one; here that is itself, so there is no socket and no partition to survive.
	# `plan_move` has no `mobile` guard on purpose: a mobile node may hold a pen,
	# it just may not be counted for durability, and the plan names this exact
	# command.
	let was = (fed_epoch $t north --profile $lane.profile)
	let out = (fed_checkout $t north $pen $pi.name --profile $lane.profile)
	let now = (fed_epoch $t north --profile $lane.profile)
	$bad = $bad + (fed_check "`checkout --to <pi>` moves the pen, and costs exactly one epoch"
		($out.ok and (fed_owner $t north $pen --profile $lane.profile) == $pi.name
			and $now == $was + 1)
		$"'($pen)' → ((fed_owner $t north $pen --profile $lane.profile)), epoch ($was) → ($now)")

	# And now the Pi writes for *real* rather than provisionally — which the HTTP
	# door can say for once, and only here: `stage::decide` answers `Write` the
	# moment the owner is me, so a non-409 *at the owner* cannot be a staged
	# write. `fed::pens_held` puts the dataset on the allow-list `Pen::Stage`
	# signs heads under, so this box may now seal it too. Home is the fenced
	# side, which is the trade being elected: the prevent posture costs home its
	# own writes for as long as the pen is away.
	let cabin = (fed_until --within (wire_round) { (fed_write $pi.door).status != 409 })
	let fenced = (fed_until --within (wire_round) { (fed_write $north.door).status == 409 })
	let refusal = (fed_write $north.door)
	$bad = $bad + (fed_check "the Pi holds the pen for real: it takes the write, home refuses it"
		($cabin and $fenced and ($refusal.body | str contains $pi.name))
		$"the Pi ((fed_write $pi.door).status), home ($refusal.status) ($refusal.body)")

	# …and back again, while still connected. `plan_move` always writes the
	# `write` line — there is no "return" spelling that deletes it — so a record
	# that has been checked out and back carries the same line it started from,
	# re-signed at a new epoch. The epoch is read at the Pi — the box that signed
	# it — so this asserts the ceremony's cost and not the wire's latency; north's side is `$restored`.
	let back = (fed_checkout $t $FED_PI_BOX $pen $north.name --profile $lane.profile)
	let restored = (fed_until --within (wire_round) { (fed_write $north.door).status != 409 })
	let still_pinned = ((fed_pins $t north $pi.name --profile $lane.profile) | is-not-empty)
	$bad + (fed_check "…and back again: one epoch each way, and the pin outlives the pen"
		($back.ok and $restored and $still_pinned
			and (fed_owner $t north $pen --profile $lane.profile) == $north.name
			and (fed_epoch $t $FED_PI_BOX --profile $lane.profile) == $now + 1)
		$"ok ($back.ok), restored ($restored), pinned ($still_pinned), owner at north \"((fed_owner $t north $pen --profile $lane.profile))\", the Pi at epoch ((fed_epoch $t $FED_PI_BOX --profile $lane.profile)) — ($back.out | str trim)")
}
