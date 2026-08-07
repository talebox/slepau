#!/bin/nu

# The suites. `test e2e` is real nginx + real services on the stack lane,
# driven by a headless node client (web/e2e/*.test.js). `test fed` is the
# two-node lane: two `talebox` boxes, two households, one placement doc.
# See docs/testing.md.

use env.nu *
use stack.nu *
use fed.nu *

const E2E_DIR = ".tmp/e2e"
const FED_DIR = ".tmp/fed"

# The dataset the head assertions seal into. Bare (not `<node>/chunk`) so it
# is nobody's by prefix: what is under test here is the wire's high-water
# comparison, not the ownership rule — that one is `web.rs`'s, and assertion
# 6 below drives it.
const FED_DATASET = "fed_probe"

# The dataset the walkthroughs move a *pen* on: chunk's own, which the lane
# gives a node prefix (see `fed_env`). Ownership follows the prefix, so this
# is the one dataset in the lane that has a pen to move at all.
const FED_PEN = "chunk"

# The dataset walkthrough 3 writes on both sides of a dropped link. Its own
# name, per box, because the whole point is that neither box touches the
# other's while they can't see each other.
const FED_PARTED = "parted"

# Walkthrough 2's session. The first user registered on an empty box becomes
# its super admin, which is the one login this lane can arrange without a
# human — and it is minted at north, which is the box that then dies.
const FED_USER = "alice"
const FED_PASS = "alice-pass-1"

# `cargo test -p <package>`.
export def "test unit" [package: string] {
	load_env_dev

	cargo test --package $package
}

# `cargo bench -p <package>`.
export def "test bench" [package: string] {
	load_env_dev

	cargo bench --package $package -- --nocapture
}

# The full stack, then the suite against it. `--one-binary` runs the
# identical tests against one `talebox` process instead of three services.
export def "test e2e" [--release, --one-binary] {
	load_env_dev

	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }
	print "[e2e] building the headless client…"
	cargo build ...$build_args -p client --features conn --bin client_headless

	let stack = (stack up --dir $E2E_DIR --release=$release --one-binary=$one_binary --label "e2e")

	let e2e_env = {
		E2E_BASE: $stack.node
		E2E_BASE_WS: $stack.ws
		E2E_CORE_BIN: $"($env.PWD)/target/($profile)/client_headless"
	}

	let code = try {
		print "[e2e] running tests…"
		# One invocation per file, in this order, on purpose: the *first*
		# register on a fresh db bootstraps the super admin + Default site,
		# and auth's rate limiter is per-ip for the whole run. `node --test
		# <glob>` would sort the files and run them concurrently.
		with-env $e2e_env { ^node --test web/e2e/stack.test.js }
		sleep 1sec
		with-env $e2e_env { ^node --test web/e2e/core.test.js }
		sleep 1sec
		with-env $e2e_env { ^node --test web/e2e/media_offline.test.js }
		0
	} catch {|e|
		print $e
		1
	}

	stack down --dir $E2E_DIR

	if $code != 0 {
		print $"E2E failed, logs in ($stack.dir)/logs/"
		# error make (not exit): fails `nu -c` runs without killing an
		# interactive shell that sourced scripts/source.nu
		error make {msg: "e2e failed"}
	}
	print "E2E passed"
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

# Two `talebox` boxes in two households on one placement doc, M1's acceptance
# and the plan's four failure walkthroughs run against them. Brings the lane
# up, asserts, always tears it down, and exits non-zero on any failure.
#
# Slow by nature, not by accident: the wire's beacon cadence is 20s
# (`fed::BEACON_SECS`) and doc/head convergence is two of them, so a run is
# minutes rather than seconds. Nothing here needs a TTY.
#
#   test fed          M1 + walkthroughs 1-4  (~4 min)
#   test fed --m1     M1 only, the fast smoke (~70 s)
export def "test fed" [
	--release
	--m1 # stop after M1's acceptance; skip the four walkthroughs
] {
	load_env_dev

	let lane = (fed up --dir $FED_DIR --release=$release --label "fed")
	let t = $lane.dir
	let north = $lane.nodes.north
	let south = $lane.nodes.south

	let failures = try {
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

		# The two facts the merged view has no column for and would need one
		# invented to get: a second connection dropped on sight, and a peer
		# refused at the door. `vreji::fed`'s module docs name both as writers
		# it deliberately does not have, so these two stay on the log.
		let n_links = (fed_log_count $t north $"Wired to ($south.name)")
		let s_links = (fed_log_count $t south $"Wired to ($north.name)")
		let dupes = ($FED_NODES | each {|n| fed_log_count $t $n "Dropping a second connection" } | math sum)
		$bad = $bad + (fed_check "exactly one connection per pair"
			($n_links == 1 and $s_links == 1 and $dupes == 0)
			$"north ($n_links), south ($s_links), duplicates dropped ($dupes)")
		let refused = ($FED_NODES | each {|n| fed_log_count $t $n "Refusing a peer" } | math sum)
		$bad = $bad + (fed_check "neither box refused the other" ($refused == 0)
			$"($refused) refusal\(s\)")

		# ── 2. a doc signed on one fences the other ───────────────────
		#
		# Re-signing the doc in force changes nothing about it and bumps the
		# epoch, which is exactly the fence under test: north's own beacon
		# task re-reads the file, hears south on an older epoch, and hands the
		# envelope over. Read back through `doc show` on south — the surface a
		# human would use.
		let was = (fed_epoch $t south --profile $lane.profile)
		fed_cli_sign $t $lane.profile
		let want = $was + 1
		let fenced = (fed_until --within (wire_round) {
			(fed_epoch $t south --profile $lane.profile) >= $want
		})
		$bad = $bad + (fed_check "a doc signed at north fences south" $fenced
			$"epoch ($was) → ((fed_epoch $t south --profile $lane.profile)) at south")

		# ── 3. heads propagate, and a wound-back node is carried ──────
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

		# ── 6. `/x/{id}` resolves at both doors ───────────────────────
		#
		# Through the *rendered* nginx of each lane, not the binary's socket:
		# `[front].x` is a proxy the renderer writes and the door decides, and
		# a lane that skipped nginx would never catch the two disagreeing.
		#
		# An id minted at north, asked of south, is a 307 to north's address.
		# The same id asked of north is north's own and is served here. And an
		# id belonging to the *Pi* is served at north too — it is `mobile` and
		# lists no `addrs`, and a 307 to a box nobody can dial is worse than a
		# replica. Both real boxes carry an address now (the blob plane needs
		# one to push a claim to), so the Pi is what keeps that third rule
		# honest; see `FED_PI` in fed.nu.
		let northern = $"($north.name)-babab"
		let southern = $"($FED_PI)-babab"
		let away = (fed_x $south.door $northern)
		$bad = $bad + (fed_check "south 307s a northern id home"
			($away.status == 307 and ($away.location | str starts-with $north.door))
			$"($away.status) → ($away.location)")
		let home = (fed_x $north.door $northern)
		$bad = $bad + (fed_check "north resolves its own id locally"
			($home.status != 307) $"($home.status)")
		let addrless = (fed_x $north.door $southern)
		$bad = $bad + (fed_check "an owner with no address is served here"
			($addrless.status != 307) $"($addrless.status) for the Pi's ($southern)")

		# `if`, never `return`: a `return` inside this `try` returns from `test
		# fed` itself, skipping the teardown below and leaving two boxes and two
		# nginxes holding the lane's ports. Learned the hard way.
		if $m1 {
			print ""
			print "  · walkthroughs 1-4 skipped \(--m1\)"
		} else {
			# The dataset the walkthroughs move a pen on — chunk's own, prefixed
			# per box by `fed_env`, because ownership follows the prefix and a
			# bare name has no pen to move.
			let pen = $"($north.name)/($FED_PEN)"
			$bad = $bad + (fed_walk_1 $lane $pen)
			$bad = $bad + (fed_walk_3 $lane)
			# 2 takes north down and 4 needs it down, in that order, so north
			# dies exactly once in a run.
			$bad = $bad + (fed_walk_2 $lane)
			$bad = $bad + (fed_walk_4 $lane $pen)
		}

		$bad
	} catch {|e|
		print $e
		1
	}

	fed down --dir $t

	if $failures != 0 {
		print $""
		print $"($failures) check\(s\) failed. Logs: ($t)/north/logs/ and ($t)/south/logs/"
		# error make (not exit): fails `nu -c` runs without killing an
		# interactive shell that sourced scripts/source.nu
		error make {msg: "test fed failed"}
	}
	print ""
	print "Two-node lane passed."
}

# `talebox doc sign` on north with no `--file`: the doc in force, re-signed.
# Nothing about the federation changes and the epoch goes up by one, which is
# the fence and nothing but the fence.
def fed_cli_sign [t: string, profile: string] {
	let exe = ($env.PWD | path join $"target/($profile)/talebox")
	let r = (^$exe doc sign ...(fed_flags $t north) | complete)
	if $r.exit_code != 0 {
		error make {msg: $"`talebox doc sign` failed:\n($r.stdout)($r.stderr)"}
	}
}

# `GET <door>/x/<id>`, without following the redirect — the whole point is
# which door answers.
def fed_x [door: string, id: string]: nothing -> record {
	let r = (http get --full --allow-errors --redirect-mode manual --max-time 5sec $"($door)/x/($id)")
	{
		status: $r.status
		location: ($r.headers.response | where name == "location" | get -o 0.value | default "")
	}
}

# How many blobs a box's pool holds. Reported by walkthrough 1's pending leg,
# so the number is visible long before anything asserts on it.
def fed_blobs [t: string, node: string]: nothing -> int {
	glob $"($t)/($node)/pool/blobs/**/*" | where {|p| ($p | path type) == file } | length
}

# Does this box hold this exact blob? The store fans out two bytes at a time
# (`pool::store::Store::path_of`), so the address is enough to find it without
# knowing the layout. Asked of the *other* box's address, this is the whole
# question M2 exists to answer.
def fed_holds [t: string, node: string, address: string]: nothing -> bool {
	if ($address | is-empty) { return false }
	glob $"($t)/($node)/pool/blobs/**/($address)" | is-not-empty
}

# Every address a box holds, by name. The store fans out two bytes at a time
# (`pool::store::Store::path_of`), so the basenames are the addresses and the
# layout doesn't have to be known here.
def fed_addresses [t: string, node: string]: nothing -> list<string> {
	glob $"($t)/($node)/pool/blobs/**/*"
	| where {|p| ($p | path type) == file }
	| each {|p| $p | path basename }
}

# What `to` is missing of what `from` holds. Empty is the whole of M2: two
# households, `copies = 2`, so neither box may hold a blob the other doesn't.
# Asked rather than counted, because two equal counts can still be two
# disjoint pools — which is exactly the state this lane was in before the
# seal learned to rank over the doc.
def fed_missing [t: string, from: string, to: string]: nothing -> list<string> {
	let theirs = (fed_addresses $t $to)
	fed_addresses $t $from | where {|a| $a not-in $theirs }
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

# ── the plan's failure walkthroughs ─────────────────────────────────
#
# docs/talebox_plan.md, "## Failure walkthroughs", one function each, in the
# order the lane runs them rather than the order they are numbered: 1 and 3
# want both boxes up, 2 kills north and 4 needs it dead, so north dies once
# per run and comes back once.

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
	let standby = (fed_write $south.door)
	$bad = $bad + (fed_check "the standby takes the write instead"
		($standby.status != 409) $"($standby.status) at south")

	let told = (fed_until --within (wire_round) {
		(fed_owner $t south $pen --profile $lane.profile) == $south.name
	})
	$bad = $bad + (fed_check "the other household learns the flip on the wire" $told
		$"south says '($pen)' is ((fed_owner $t south $pen --profile $lane.profile))'s")

	# And back, so the lane ends where it started. Run at south for the same
	# reason the outbound leg ran at north — south is the box losing the pen
	# now, and it has no address for north to have dialed it at.
	let back = (fed_checkout $t south $pen $north.name --profile $lane.profile)
	let restored = (fed_until --within (wire_round) { (fed_write $north.door).status != 409 })
	$bad = $bad + (fed_check "the pen returns, and the original owner writes again"
		($back.ok and $restored and (fed_owner $t north $pen --profile $lane.profile) == $north.name)
		$"'($pen)' back with ((fed_owner $t north $pen --profile $lane.profile))")

	# **M2's acceptance sentence**: a blob sealed at north appears at south
	# per policy, without a human. `[policy.default]` in the join body asks
	# for `copies = 2` across `spread = "households"`, and the two boxes are
	# two households — so every blob either side seals belongs on both.
	#
	# Nobody copies it over the wire: the seal's `ensure_durable` ranks the
	# manifest over the doc's `placement_nodes()`, finds it short, and the
	# `Placer` pushes a *claim* to the other box, which pulls the bytes over
	# the node-key-authenticated HTTP plane asserted above and re-derives the
	# address before it writes them. `heal.rs` runs the same census on a
	# cadence for anything the seal missed — the lane turns both down to
	# seconds (`TALEBOX_HEAL_*` in fed.nu) so a pass lands inside a test.
	let spread = (fed_until --within (wire_round) {
		(fed_missing $t north south | is-empty)
	})
	let short = (fed_missing $t north south)
	$bad = $bad + (fed_check "every blob sealed at north is at south too, with no human"
		$spread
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
# writes its own prefixes on its own LAN. No split brain, only staleness.
def fed_walk_3 [lane: record]: nothing -> int {
	let t = $lane.dir
	let north = $lane.nodes.north
	let south = $lane.nodes.south
	let mine = $"($north.name)/($FED_PARTED)"
	let theirs = $"($south.name)/($FED_PARTED)"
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
	$bad = $bad + (fed_check "authorship is untouched: each side writes its own prefixes"
		((fed_high $t north $mine) == 1 and (fed_high $t south $theirs) == 1)
		$"($mine) at ((fed_high $t north $mine)), ($theirs) at ((fed_high $t south $theirs))")

	# One beacon and a bit. If the wire were up this would have carried by
	# now, so a high-water still at zero is the partition and not the clock.
	sleep 25sec
	$bad = $bad + (fed_check "no split brain: neither box touches the other's while parted"
		((fed_high $t south $mine) == 0 and (fed_high $t north $theirs) == 0)
		$"south has ((fed_high $t south $mine)) of north's, north ((fed_high $t north $theirs)) of south's")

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
	# and serves the request anyway, because the family's `K_PUBLIC` verifies
	# the token offline. The anonymous 403 beside it is what makes the 200 mean
	# "the token was read" rather than "this door lets everybody in".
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
	let standby = (fed_write $south.door)
	$bad = $bad + (fed_check "the replacement serves the dataset it now owns"
		($standby.status != 409) $"($standby.status) at south")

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
      in that function and is not built.")
}
