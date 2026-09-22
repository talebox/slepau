#!/bin/nu

# **Two boxes, one family — and a Pi in the glovebox.** The `fed` lane:
# `talebox` binaries with separate pools, separate DBs, separate node keys and
# different households, joined into one record by the real ceremony.
#
#   fed up                 # -> north on :8140, south on :8160
#   fed up --pi            # …and the campsite Pi on :4180, its own front door
#   fed pi up              # the Pi alone, later, onto a lane already running
#   fed logs / fed status / fed doc / fed down
#   test fed               # …the same lane, with assertions (scripts/test.nu)
#
# It is `stack up`'s shape twice over — same `spawn_service`, same pid-file
# bookkeeping, same "everything under one directory so `fed down` can find it
# from another shell" — on the `fed_north` and `fed_south` lanes of
# config/routes.toml (+140 and +160).
#
# The third box is the camping trip's (docs/talebox_plan.md, walkthrough 5):
# `FED_PI_BOX`, household `campsite`, mobile, address-less, shared-stage mode
# on, and running the node binary's own front door instead of an nginx — which
# is what a Raspberry Pi in a glovebox actually is. It is enrolled by the same
# join ceremony from the first second and *started* only when somebody drives
# somewhere, because M1 asserts one peer per box.
#
# ## What makes it a federation and not two boxes
#
# | key | shared? | why |
# |---|---|---|
# | `K_FAMILY` | shared | the family key **seals**; two of them and south can't read north's blobs |
# | `K_ROOT` / `K_ROOT_PUB` | shared | the root key **signs the doc**; a doc signed under another root is a stranger's |
# | `K_SECRET`/`K_PUBLIC` | shared | the service-token pair only; sessions are box-signed (`talebox-session-v1`, `iss = <box>`) and verified against the record in force |
# | `K_NODE` | **per node** | the node key **signs heads** and proves the box on the wire; two nodes sharing one are one node with two addresses, and `Doc::check` refuses the doc outright |
# | `POOL_HOUSEHOLD` | **per node** | the unit a number on `facts`/`blobs` counts — two boxes under one roof are one fire, so `blobs = 2` over one household can never be satisfied |
# | `TALEBOX_STAGE` | **the Pi's alone** | shared-stage mode is one box's local posture, not a field the record grants; on a household it would set `Pen::Stage` and stop it sealing its own notes |
# | `REVOKED_PATH` / `DEVICES_PATH` / `PUSH_PATH` / `POCKET_DIR` | **per node** | auth's projections and the gossip spool — what a *box* knows about devices and revocations. Shared, the file would carry what the wire is supposed to, and the lane would pass with the gossip broken; at the `keys/` defaults it also overwrites the dev lane's own registry |
#
# Getting that table wrong is the one bug this lane can't detect for you, so
# it is written down rather than implied by the code below.
#
# ## The ceremony, in the order `fed up` runs it
#
# All of it through the real CLI — a lane that fakes the join tests nothing.
#
# 1. `talebox doc init --household north` on north's pool. Mints the family
#    key, north's node key and the family root key, and signs an epoch-1 doc
#    naming north (root tier).
# 2. `talebox doc init --household south` on south's pool, then the same on the
#    Pi's with `--household campsite`, **all under the same root key**. Each
#    mints its own box key and signs its own epoch-1 doc. The step exists to
#    get each box `key` out of the tool that owns it; the docs it writes are
#    replaced two steps later. The Pi is here even though nothing starts it —
#    a key written down in this file is a node that cannot prove itself on the
#    wire the day something asks it to.
# 3. `talebox doc show --body` on each — the signed TOML, which is the thing
#    you redirect, edit, and hand back to `doc sign --file`.
# 4. The edit: one body naming all three boxes, north and south keeping their
#    `at` and the Pi having none, so `fed::should_dial` sends the address-less
#    side out and exactly one connection exists per pair.
# 5. `talebox doc sign --file join.toml` on north → epoch 2.
# 6. `talebox doc push` on north, then the delivery it names: copy north's
#    `fed/doc.json` into the others' `fed/`. `push` has no wire to hand a doc
#    to *yet* (see `deliver` in slepau/talebox/src/doc.rs), and it says so — so
#    the lane does what it says, and every box boots already enrolled.
#
# Only after that do the processes start, because the handshake is checked
# against the doc: a south that isn't in north's doc is refused at the door,
# and a north that isn't in south's is refused right back. **The join is
# out-of-band by construction; everything after it is on the wire.**

use env.nu *
use nginx.nu *
use stack.nu [
	spawn_service, pid_alive, pid_of, kill_pidfile, free_ports, assert_spawned,
	tail_logs, node_service_env, fed_req, fed_session, lanes
]
use weather.nu [weather_spawn, weather_stop, weather_read, weather_set, weather_ports]
use build.nu [cargo_profile]
use lease.nu *

# Where the lane lives unless told otherwise — the three fed lanes share one
# home in the lane registry (stack.nu's `lanes`).
export def fed_dir []: nothing -> string { $env.PWD | path join (lanes).fed_north.home }

# The lane's home, expanded — every command takes `--dir` and defaults it
# here, once (docs/dedup_2026-08-30.md 3.3).
#
# The default is a *live lease* first — a run whose shift moved it to
# `.tmp/fed/<shift>` — then the registry home. `fed up` itself uses
# `fed_base`: it must not adopt a standing lane's home as its new base.
#
# `--env`: the resolved home's lease carries the shift, so every caller
# that then reads `fed_ports` (`fed status`, `fed box up`, `fed link up`, …)
# sees the same numbers the lane was raised on. A home with no lease marker
# leaves the caller's shift alone.
export def --env fed_t [dir: any]: nothing -> string {
	let t = if ($dir | is-not-empty) {
		lease_resolve $dir
	} else {
		let live = (lane_leases | where {|l| ($l | get -o suite) == "fed" and $l.live })
		if ($live | is-empty) { fed_dir } else {
			$live | sort-by started | last | get home | path expand
		}
	}
	let marker = $"($t)/lease.json"
	if ($marker | path exists) {
		let m = (try { open $marker } catch { null })
		let shift = $m | get -o shift
		if $shift != null { $env.TALEBOX_LANE_SHIFT = ($shift | into string) }
	}
	$t
}

# Where a *new* fed run lives unless told otherwise: the registry's home,
# never a live lease's (which is a lane already standing).
export def fed_base [dir: any]: nothing -> string {
	$dir | default (fed_dir) | path expand
}

# The node binary a profile names (docs/dedup_2026-08-30.md 3.3).
export def fed_exe [profile: string]: nothing -> string {
	$env.PWD | path join $"target/($profile)/talebox"
}

# The two households `fed up` raises, in the one order everything iterates
# them: north first, because north holds the pen.
export const FED_NODES = [north south]

# **The camping trip's Pi** (docs/talebox_plan.md, walkthrough 5): a third
# real box, in a third household, mobile and address-less.
#
# `FED_PI_BOX` is what this lane calls it wherever a directory, a log, a pid
# file or a `POOL_HOUSEHOLD` is meant — the same "named for the household it
# runs" rule north and south follow.
export const FED_PI_BOX = "campsite"


# Every box this lane can raise, in the order everything iterates them.
#
# The Pi is on disk, in the doc and in `lane.json` from the first second; its
# *process* starts only when somebody drives to a campsite (`fed pi up`, or
# `fed up --pi`). Kept out of `FED_NODES` because M1 asserts one peer per box,
# and a third node beaconing from boot would make that two.
export const FED_BOXES = [north south campsite]

# A node's lane in config/routes.toml. `north` -> `fed_north`. Every box has
# one now, the campsite included — [lanes.fed_campsite] is the entry a
# comment here used to prescribe, and its landing retired `fed_pi_ports`
# and `fed_ports`' campsite branch exactly as promised.
export def fed_lane [node: string]: nothing -> string { $"fed_($node)" }

# The weather shim's ports (`fed up --weather`, docs/net_testing.md): each
# household's door gets a weathered twin at +5, and the control door sits
# at north's +9. Derived from the doors they front so a lane offset change
# carries them along, and outside every lane's own port block.
#
# A link is named for the *path* it degrades: `south_north` is the address
# south dials to reach north's door — the one the doc advertises for north
# when the lane is weathered — and `north_south` the reverse. Both planes
# ride each link: the `/fed/stream` websocket and the blob/union/gossip
# HTTP hops, degraded together, exactly as a bad uplink would.
export def fed_weather_ports []: nothing -> record {
	let n = (weather_ports (fed_ports north).nginx)
	let s = (weather_ports (fed_ports south).nginx)
	{
		south_north: $n.door
		north_south: $s.door
		control: $n.control
	}
}

# A box's ports: `{web: 4140, auth: 4141, …, nginx: 8140}`.
#
# **The Pi's `nginx` is its web port, and that is not a fudge.** The Pi runs
# no nginx — the node binary carries its own front door, generated by
# talebox's `build.rs` from the same config/routes.toml, and a Raspberry Pi
# in a glovebox is exactly the box that table means when it says a family
# node needs no nginx at all. So on that one box "the door" and "the
# binary's own listener" are the same port — [lanes.fed_campsite] writes it
# down that way — and every reader that asks for either (`fed_alive`,
# `fed_door_answers`, `lane.nodes.campsite.door`) gets the right answer
# without learning that the Pi is special.
export def fed_ports [box: string]: nothing -> record {
	route_ports (fed_lane $box)
}

# The keys the whole family shares, all under `<t>/keys` — never the repo's
# real `keys/`, which config/dev.toml would otherwise point them at.
export def fed_keys [t: string]: nothing -> record {
	{
		K_FAMILY: $"($t)/keys/family.k"
		K_ROOT: $"($t)/keys/root.k"
		K_ROOT_PUB: $"($t)/keys/root.pub"
		K_SECRET: $"($t)/keys/secret.k"
		K_PUBLIC: $"($t)/keys/public.k"
	}
}

# One box's directory: nginx prefix, logs, dbs, pool and its own node key.
export def fed_home [t: string, node: string]: nothing -> string { $"($t)/($node)" }

# The `--pool/--k-*` flags every `talebox doc`/`seal` invocation takes. Passed
# explicitly rather than through the environment because these commands run
# from a shell that has `load_env_dev`'s `keys/` paths in it, and a ceremony
# that silently signed with the developer's own root key would be a very bad
# surprise.
export def fed_flags [t: string, node: string]: nothing -> list<string> {
	let k = (fed_keys $t)
	[
		"--pool" $"(fed_home $t $node)/pool"
		"--k-family" $k.K_FAMILY
		"--k-node" $"(fed_home $t $node)/node.k"
		"--k-root" $k.K_ROOT
		"--k-root-pub" $k.K_ROOT_PUB
	]
}

# One box's whole environment. The per-service prefixes are `stack.nu`'s
# `node_env`, because it is the same binary carrying the same routers; what
# this adds is the half of the table at the top of this file that differs per
# node.
export def fed_env [t: string, node: string]: nothing -> record {
	let root = $env.PWD
	let home = (fed_home $t $node)
	let ports = (fed_ports $node)
	mut e = (fed_keys $t) | merge {
		K_NODE: $"($home)/node.k"
		# Per box, like a real one: auth writes the device registry and the
		# revocation watermarks beside its keys, and every slepau on *that* box
		# reads them. At their `keys/` defaults every box would share one file
		# — and share it with the dev lane, whose auth would then forget its
		# own devices (see `stack.nu`'s `stack_keys`). Gossip carries a
		# watermark between boxes; the filesystem must not.
		REVOKED_PATH: $"($home)/revoked.json"
		REVOKED_CARRY_PATH: $"($home)/revoked.carry.json"
		DEVICES_PATH: $"($home)/devices.json"
		PUSH_PATH: $"($home)/push.json"
		POCKET_DIR: $"($home)/pocket"
		POOL_FOLDER: $"($home)/pool"
		POOL_HOUSEHOLD: $node
		DB_PATH_LOG: $"($home)/vreji_db"
		TALEBOX_DATA: $home
		# The ceremony above already minted every key and signed the doc, and
		# the escrow step wants a TTY a test hasn't got.
		TALEBOX_FIRST_BOOT: "0"
		TALEBOX_WEB_SOCKET: $"127.0.0.1:($ports.web)"
		TALEBOX_WEB_DIST: $"($root)/web/dist"
		# `update::Paths` defaults to the directory the binary sits in, and both
		# boxes are the same binary — so without this the two would share one
		# crash-loop counter and each other's rollback state.
		TALEBOX_BINARY: $"($home)/talebox"
		RATE_LIMIT_FACTOR: "1000"
		# Heal on a cadence a test can watch, repairing on sight. Both are
		# deliberately *not* the defaults (6h, and one hour of hysteresis): the
		# window exists so a rebooting box doesn't re-replicate terabytes, and
		# a lane that waited it out would take an hour to assert one copy.
		# `slepau/talebox/src/heal.rs` warns when it sees the 0.
		TALEBOX_HEAL_SECS: "10"
		TALEBOX_HEAL_MISSING_SECS: "0"
	}
	# **The other household's door is this box's directory**
	# (`docs/family_directory.md`, "Publication is a task"): every box
	# answers `/f/`, so a two-box family is two phone books and each
	# publishes the record in force to the other — once at boot and after
	# every accepted epoch, over the rendered door a client would use. The
	# Pi, which only a campsite starts, publishes to north like the
	# household it visits; its own door is nobody's phone book until a
	# family asks it.
	let elsewhere = if $node == "north" { "south" } else { "north" }
	$e = ($e | merge {
		TALEBOX_DIRECTORY_PUBLISH: $"http://127.0.0.1:((fed_ports $elsewhere).nginx)"
	})
	# The campsite Pi is the one box a human elected as a shared stage
	# (`common::stage::STAGE_VAR`). Deliberately not the two households: a doc
	# delivery would then give them `pool::head::Pen::Stage`, and a box that may
	# only sign heads for what it owns while it *is* the owner of nothing yet
	# cannot seal its own first snapshot. That is not a fence, it is an outage —
	# `fed::Node::set_pen` says the same thing from the other side.
	if $node == $FED_PI_BOX {
		$e = ($e | merge {TALEBOX_STAGE: "1"})
	}
	# The per-service table is stack.nu's `node_service_env` — one copy for
	# every lane (docs/dedup_2026-08-30.md, item 1.1). This box's DB_PATH_LOG
	# above stays: the node's vreji folder is per-box, not per-service.
	$e = ($e | merge (node_service_env $home $ports))
	# **Every box seals chunk's history into the bare `chunk` dataset; the pen
	# is the record's explicit line, not a prefix.**
	#
	# Ownership follows `[datasets.chunk] write` (`common::federation::
	# Doc::owner_of`), and the join body below names north — so north is the
	# box that folds chunk's writes and `talebox doc checkout chunk` is the
	# ceremony that moves the pen. Nothing per-box is spelled here: a dataset
	# name is bare only now (`Heads::check_name` refuses the slash), and the
	# Pi's chunk writes are foreign by construction, which is the posture
	# walkthrough 5's stage legs assert.
	#
	# Only chunk is named: `auth` is the one deliberately global dataset and
	# stays on its own default, or a box would fence itself out of its own
	# logins.
	$e = ($e | merge {CHUNK_POOL_DATASET: "chunk"})
	$e
}

# One box's node process, in the background, with its log **appended** to.
#
# Not `stack.nu`'s `spawn_service`, which truncates: the walkthroughs stop and
# start boxes on purpose, and a log that begins again on every boot throws
# away the line that says why the box came back different. One box, one story.
def fed_spawn [t: string, node: string, --profile: string = "debug"] {
	let home = (fed_home $t $node)
	let exe = (fed_exe $profile)
	mkdir $"($home)/logs"
	with-env (fed_env $t $node) {
		^sh -c $"nohup '($exe)' >> '($home)/logs/talebox.log' 2>&1 & echo \$! > '($home)/logs/talebox.pid'"
	}
}

# One box's nginx prefix, rendered from config/routes.toml.
#
# The Pi gets none: it answers on the node binary's own front door (see
# `fed_ports`), which is also why `fed link down` has no meaning for it and
# why cutting the campsite off means dropping the *households'* doors.
def fed_nginx_render [t: string, box: string] {
	if $box == $FED_PI_BOX { return }
	let home = (fed_home $t $box)
	nginx render (fed_lane $box) --out $home --web $"($env.PWD)/web/dist" --media-dir $"($home)/media" --media-cache-dir $"($home)/media_cache" --quiet
}

# One box's nginx — the household's front door, and the address the doc
# advertises for north, which is what makes stopping it a *link* drop rather
# than a box death.
#
# A no-op for the Pi, which has nothing rendered to start: the pair of guards
# here and in `fed_nginx_render` is what lets every loop over `FED_BOXES` stay
# a plain loop.
def fed_nginx_start [t: string, node: string] {
	if $node == $FED_PI_BOX { return }
	nginx start (fed_home $t $node)
}

# `talebox <args>`, in the foreground, with its output captured, and a
# non-zero exit turned into a nushell error. Every ceremony step goes through
# here so a refusal stops the lane where it happened rather than showing up
# forty seconds later as "the doc never arrived". Exported so test.nu drives
# the same CLI instead of a twin (docs/dedup_2026-08-30.md 2.5).
export def fed_cli [profile: string, ...args: string]: nothing -> string {
	let exe = (fed_exe $profile)
	let r = (^$exe ...$args | complete)
	if $r.exit_code != 0 {
		error make {msg: $"`talebox ($args | str join ' ')` failed \(($r.exit_code)\):\n($r.stdout)($r.stderr)"}
	}
	$r.stdout
}

# The doc body a box holds, as the signed TOML — `doc show --body`, parsed.
export def fed_body [t: string, node: string, --profile: string = "debug"]: nothing -> record {
	fed_cli $profile doc show "--body" ...(fed_flags $t $node) | from toml
}

# One box's whole `talebox doc show` report, as text.
#
# `fed_epoch` and `fed_owner` read one fact each out of this; what wants the
# whole thing is an assertion about the *report* — a per-node placement verdict
# a human is meant to read before signing. Re-deriving it from the body would
# assert the rule and not the sentence.
export def fed_show [t: string, node: string, --profile: string = "debug"]: nothing -> string {
	fed_cli $profile doc show ...(fed_flags $t $node)
}

# The epoch a box is fenced at, off its own `doc show`. The reporting surface
# a human uses, on purpose: a lane that read `fed/epoch.json` directly would
# pass on a box whose `doc show` lies.
export def fed_epoch [t: string, node: string, --profile: string = "debug"]: nothing -> int {
	let out = (fed_cli $profile doc show ...(fed_flags $t $node))
	# A box with no doc at all prints the friendly "federation of zero"
	# notice, which has no epoch line — that is a 0, not a parse failure.
	let line = ($out | lines | where {|l| $l | str trim | str starts-with "epoch " } | get -o 0)
	if ($line | is-empty) { return 0 }
	$line | parse -r 'epoch\s+(?<n>\d+)' | get -o 0.n | default "0" | into int
}

# The one box this body calls itself in the record — one quint, and the first
# quint of every id it mints.
def fed_name [body: record]: nothing -> string { $body.boxes | columns | first }

# The box key `doc init` minted for this box, `"ed25519:"` and hex, out of the
# tool that owns it. Never invented here: a made-up key is a box that cannot
# prove itself on the wire the day something asks it to.
def fed_box_key [body: record]: nothing -> string {
	$body.boxes | get (fed_name $body) | get key
}

# The dataset walkthrough 3 writes on both sides of a dropped link: one per
# household, each named `parted_<quint>` and each named as its own `write` by
# the join body, so neither box touches the other's while they can't hear
# each other. Exported because scripts/test.nu builds the same names.
export const FED_PARTED = "parted"

# The join: one signed body naming both households and the Pi.
#
# North and south keep an address each, and the Pi has none: `at` is what
# `fed::should_dial` reads, and its tiebreak still leaves exactly one dial per
# pair (asserted in M1). South needs an address for a second reason the wire
# doesn't care about: the blob plane is HTTP, so a `Placer` at north pushes its
# claim to *this* address. The Pi is `mobile`, so it lists no `at` — it dials
# out, like a client.
def fed_join_body [
	north: record
	south: record
	pi: record
	addr: string
	south_addr: string
]: nothing -> string {
	let n = (fed_name $north)
	let s = (fed_name $south)
	let p = (fed_name $pi)
	# `epoch` is required to be non-zero by `Doc::check` and is then
	# overwritten by `Fed::sign` with `seen + 1`; `format` is stamped by the
	# same call, so it is deliberately not written here (this file would
	# otherwise pin a version number it has no business knowing).
	[
		"# The join, epoch 2: two boxes, two households, one family."
		"epoch = 1"
		""
		"# The lane's family opts into discovery: the index is one of the"
		"# surfaces `test fed` checks, and a record that says nothing is"
		"# invisible there by design (`docs/family_directory.md`)."
		"listing = true"
		""
		"[dataset_defaults]"
		"# Said out loud rather than left implicit: facts everywhere, bytes on"
		"# two households, any member may write, ninety daily seals then twelve"
		"# monthly. Two households exist precisely so `blobs = 2` can be"
		"# satisfied. The Pi is a third household and deliberately doesn't help:"
		"# it is `mobile`, and a mobile box is never counted."
		'facts = "everywhere"'
		"blobs = 2"
		'write = "member"'
		'history = "90d,12m"'
		""
		$"[boxes.($n)]"
		$"key = \"(fed_box_key $north)\""
		$"household = \"($north.boxes | get $n | get household)\""
		"share = 1"
		$"at = [\"($addr)\"]"
		"root = true"
		""
		$"[boxes.($s)]"
		$"key = \"(fed_box_key $south)\""
		$"household = \"($south.boxes | get $s | get household)\""
		"share = 1"
		$"at = [\"($south_addr)\"]"
		""
		$"[boxes.($p)]"
		"# The camping-trip Pi (docs/talebox_plan.md, walkthrough 5). A real box"
		"# with a real minted key, in a third household, that nothing starts until"
		"# somebody drives to a campsite (`fed pi up`). Mobile, and so with no"
		"# address anybody could dial even at home — it dials out, like a client."
		"# Two properties ride on that pair and no two addressed boxes can show"
		"# them: an owner the record gives no address for is served from a replica"
		"# rather than 307'd at a box nobody can reach, and a `mobile` box is"
		"# excluded from `placement_nodes()` entirely — pins hold, never count — so"
		"# `blobs = 2` still means the two real households and not three."
		"# The name is derived from the key below, like every box's: `Doc::check`"
		"# refuses a record that names a key off its key."
		$"key = \"(fed_box_key $pi)\""
		$"household = \"($FED_PI_BOX)\""
		"share = 0"
		"at = []"
		"mobile = true"
		""
		"[datasets.chunk]"
		"# The pen. Chunk's dataset is bare and the record names exactly one"
		"# writer, so `doc checkout` has a line to move and a write at any other"
		"# box is fenced — or staged — exactly as the failure walkthroughs assert."
		$"write = \"($n)\""
		""
		$"[datasets.($FED_PARTED)_($n)]"
		"# One writer per side, so walkthrough 3's households can each write"
		"# their own history while they can't hear each other."
		$"write = \"($n)\""
		""
		$"[datasets.($FED_PARTED)_($s)]"
		$"write = \"($s)\""
		""
	] | str join "\n"
}

# Runs the join ceremony against three empty directories and returns
# `{north: <quint>, south: <quint>, campsite: <quint>, epoch: 2, addr: <north's door>}`.
export def "fed join" [
	--dir: string # the lane's home (default .tmp/fed)
	--profile: string = "debug"
	--weather # advertise the weather shim's doors instead of the real ones
]: nothing -> record {
	let t = (fed_t $dir)
	# With `--weather` the doc advertises the shim's twins: the peers then
	# *only* know each other through the shim, which is the one-line
	# interposition docs/net_testing.md counts on — the doc's `at` is the
	# only route south has to north.
	let w = (fed_weather_ports)
	let addr = if $weather {
		$"http://127.0.0.1:($w.south_north)"
	} else {
		$"http://127.0.0.1:((fed_ports 'north').nginx)"
	}
	let south_addr = if $weather {
		$"http://127.0.0.1:($w.north_south)"
	} else {
		$"http://127.0.0.1:((fed_ports 'south').nginx)"
	}
	# Self-contained, so the ceremony can be run against a bare directory
	# without `fed up` having laid one out first.
	mkdir $"($t)/keys" $"($t)/ceremony" ...($FED_BOXES | each {|b| fed_home $t $b })

	# 1 + 2 — each box writes its own epoch-1 doc, under one root key. Three
	# boxes and not two: the Pi's box key has to come out of the tool that owns
	# it as well, even though nothing starts its process until walkthrough 5.
	# The alternative — a key written down in this file — is a box that cannot
	# prove itself on the wire the day the lane asks it to.
	#
	# `doc init` refuses a box that knows no address of its own
	# (`first_boot::my_addrs`, and the dev config's `TALEBOX_WEB_SOCKET` is a
	# wildcard, which names no host). Each box founds itself at its own door;
	# the join then replaces north's and south's with the shim's twins when the
	# lane asked for weather.
	for box in $FED_BOXES {
		let door = if $box == $FED_PI_BOX {
			$"http://127.0.0.1:((fed_ports $box).web)"
		} else {
			$"http://127.0.0.1:((fed_ports $box).nginx)"
		}
		with-env {TALEBOX_ADDR: $door} {
			fed_cli $profile doc init ...(fed_flags $t $box) "--household" $box | ignore
		}
	}
	# 3 — the signed bodies, out of the tool that owns them.
	let north = (fed_body $t north --profile $profile)
	let south = (fed_body $t south --profile $profile)
	let pi = (fed_body $t $FED_PI_BOX --profile $profile)
	# 4 — the edit.
	let join = $"($t)/ceremony/join.toml"
	fed_join_body $north $south $pi $addr $south_addr | save --force $join
	# 5 — epoch+1, root key required.
	fed_cli $profile doc sign "--file" $join ...(fed_flags $t north) | ignore
	# 6 — push says who it would reach and how a peer takes it today; then
	# the lane does exactly that.
	fed_cli $profile doc push ...(fed_flags $t north) | ignore
	for box in [south $FED_PI_BOX] {
		cp $"($t)/north/pool/fed/doc.json" $"($t)/($box)/pool/fed/doc.json"
	}

	for box in [south $FED_PI_BOX] {
		let epoch = (fed_epoch $t $box --profile $profile)
		if $epoch < 2 {
			error make {msg: $"The join didn't take: ($box) is at epoch ($epoch), expected 2. See ($t)/ceremony/join.toml."}
		}
	}
	{north: (fed_name $north), south: (fed_name $south), epoch: (fed_epoch $t south --profile $profile), addr: $addr}
	| insert $FED_PI_BOX (fed_name $pi)
}

# Is the box's own listener answering right now? `/version` is the node's,
# not a slepau's, so it needs no dist and no db — which is what makes it the
# liveness check. Asked straight at `[web].port`, never through nginx, so a
# door that is down and a box that is down stay two different facts.
# (`stack up` asks the same question with web/e2e/wait_up.mjs — e2e owns the
# JS twin; docs/dedup_2026-08-30.md 3.9.)
export def fed_alive [node: string]: nothing -> bool {
	let url = $"http://127.0.0.1:((fed_ports $node).web)/version"
	try { (http get --max-time 1sec $url | get -o name) == "talebox" } catch { false }
}

def fed_up_yet [node: string]: nothing -> bool {
	fed_until --within 30sec { fed_alive $node }
}

# Brings the whole lane up in the background and returns
# `{dir, profile, epoch, addr, nodes: {north: {…}, south: {…}, campsite: {…}}}`.
#
# All three boxes are laid out, enrolled and written into `lane.json`; only the
# two households are *started* unless `--pi`. See `FED_BOXES`.
#
# Wipes the previous lane first: a cold start every time is the point, and a
# federation that only works on a directory it has already run in is a
# federation that only works once.
export def --env "fed up" [
	--dir: string # the lane's home (default .tmp/fed)
	--release
	--label: string = "fed"
	--pi # start the campsite Pi too (docs/talebox_plan.md, walkthrough 5)
	--weather # put the tcima shim between the households (`fed weather` turns the dial)
]: nothing -> record {
	load_env_dev

	let root = $env.PWD
	let base = (fed_base $dir)
	# A shift of our own, or the one an outer suite already holds. Set before
	# any port is read, so all three boxes' lanes move together — and set in
	# the *caller's* frame (`--env`), because the bare readers `fed_alive` and
	# `fed_door_answers` take only a node name: this var is their whole
	# contract, and a shift that died with this call left them asking shift 0
	# — another lane's door when 0 is the busy one.
	let lease = (lane_lease "fed" $base ($FED_BOXES | each {|b| fed_lane $b }) --weather=$weather)
	$env.TALEBOX_LANE_SHIFT = ($lease.shift | into string)
	let t = ($lease.home | path expand)
	let cargo = (cargo_profile $release)
	let profile = $cargo.profile
	let bins = (["--bin" "talebox" "--bin" "gen_key"] | append (if $weather { ["--bin" "tcima"] } else { [] }))
	# The Pi is a box on disk either way; this is only whether it is running.
	let started = if $pi { $FED_BOXES } else { $FED_NODES }

	print $"[($label)] building the node binary…"
	cargo build ...$cargo.args ...$bins

	# Leftovers from an interrupted run would hold our ports — every box's, not
	# just the started ones, because the previous run may have raised the Pi —
	# and the weather shim's, which a previous `--weather` run may hold.
	free_ports ($FED_BOXES | each {|b| fed_ports $b | values } | flatten
		| append (fed_weather_ports | values))

	rm -rf $t
	# `fed join` lays out the rest; this one is needed before it, because
	# `gen_key` writes the family's PASETO keyring into it. The lease marker
	# lands before anything that can fail, so a bring-up that dies half-way
	# still releases its shift from the lane's own home.
	mkdir $"($t)/keys"
	lease_mark $t $lease
	for box in $FED_BOXES {
		let home = (fed_home $t $box)
		fed_nginx_render $t $box
		# `media`/`media_cache` are KURJI_MEDIA_FOLDER/KURJI_CACHE_FOLDER's
		# *values* (stack.nu's `node_service_env`) — the rename moved the env
		# prefix and left every path alone.
		mkdir $"($home)/logs" $"($home)/vreji_db" $"($home)/media" $"($home)/media_cache"
	}
	# One PASETO keyring for the family: a session minted at either door
	# verifies at the other, which is what "one family" means to a phone — and
	# what lets a token minted at home verify at a campsite with no WAN.
	with-env (fed_keys $t) { ^$"($root)/target/($profile)/gen_key" }
	print $"[($label)] keys + dirs ready"

	let doc = (fed join --dir $t --profile $profile --weather=$weather)
	print $"[($label)] joined: north is '($doc.north)', south is '($doc.south)', the Pi is '($doc | get $FED_PI_BOX)', doc epoch ($doc.epoch)"

	# The shim first, so the doors the doc advertises exist before anything
	# dials them — the dialers would retry through backoff anyway, but a lane
	# that opens with a minute of refusals reads like a broken one.
	let w = (fed_weather_ports)
	if $weather {
		weather_spawn $"($t)/weather" $w.control {
			south_north: {listen: $w.south_north, upstream: (fed_ports north).nginx}
			north_south: {listen: $w.north_south, upstream: (fed_ports south).nginx}
		} --profile $profile
	}

	for box in $started {
		# Every box's chunk writes the bare `chunk` dataset; the join body names
		# north, so the campsite's writes are foreign — staged on a stage, fenced
		# otherwise — exactly as walkthrough 5's legs assert.
		fed_spawn $t $box --profile $profile
		fed_nginx_start $t $box
	}
	print $"[($label)] ($started | length) boxes spawned, checking liveness…"
	sleep 500ms

	for box in $started {
		let home = (fed_home $t $box)
		# The Pi has no nginx: its front door is the binary's own (`fed_ports`).
		let parts = if $box == $FED_PI_BOX { [talebox] } else { [talebox nginx] }
		assert_spawned ($parts | each {|n|
			{name: $"($box)'s ($n)", pidfile: $"($home)/logs/($n).pid", log: $"($home)/logs/($n).log"}
		}) {|| fed down --dir $t }
	}
	if $weather {
		assert_spawned [{name: "the weather shim", pidfile: $"($t)/weather/tcima.pid", log: $"($t)/weather/tcima.log"}] {|| fed down --dir $t }
	}
	for box in $started {
		if not (fed_up_yet $box) {
			fed down --dir $t
			error make {msg: $"($box) never answered on :((fed_ports $box).web), see (fed_home $t $box)/logs/"}
		}
	}

	let lane = {
		dir: $t
		profile: $profile
		# The shift every `ports`/`door` below was derived at; `test fed`
		# states it in its own frame, where the bare readers live.
		shift: $lease.shift
		epoch: $doc.epoch
		addr: $doc.addr
		# What `fed weather` needs to find the dial from another shell; null
		# when the lane runs bare.
		weather: (if $weather {
			{
				control: $w.control
				links: {
					south_north: $"http://127.0.0.1:($w.south_north)"
					north_south: $"http://127.0.0.1:($w.north_south)"
				}
			}
		} else { null })
		nodes: ($FED_BOXES | reduce -f {} {|box, acc|
			$acc | insert $box {
				name: ($doc | get $box)
				household: $box
				home: (fed_home $t $box)
				ports: (fed_ports $box)
				# The Pi's `nginx` *is* its web port, so this reads right for it too.
				door: $"http://127.0.0.1:((fed_ports $box).nginx)"
				node: $"http://127.0.0.1:((fed_ports $box).web)"
			}
		})
	}
	# On disk so `fed status`, `fed logs` and `test fed` can find the lane
	# from a different shell than the one that raised it.
	$lane | to json | save --force $"($t)/lane.json"

	print $"[($label)] north  ($doc.north)  ($lane.nodes.north.door)   logs: ($lane.nodes.north.home)/logs/"
	print $"[($label)] south  ($doc.south)  ($lane.nodes.south.door)   logs: ($lane.nodes.south.home)/logs/"
	let pi_box = ($lane.nodes | get $FED_PI_BOX)
	let pi_state = if $pi { "up" } else { "enrolled, not started — `fed pi up`" }
	print $"[($label)] pi     ($pi_box.name)  ($pi_box.door)   ($pi_state)"
	if $weather {
		print $"[($label)] weather between the households — clear for now. `fed weather south_north storm` to change it; report: ($t)/weather/weather.log"
	}
	print $"[($label)] beacons ride a 20s cadence, so the wire settles within (wire_round)."
	$lane
}

# The lane as `fed up` left it, or null.
export def fed_lane_state [--dir: string]: nothing -> any {
	let t = (fed_t $dir)
	let path = $"($t)/lane.json"
	if not ($path | path exists) { return null }
	try { open $path } catch { null }
}

# Tears the lane down. Best-effort, like `stack down`: the pids are often
# already gone by the time we look.
export def "fed down" [--dir: string] {
	let t = (fed_t $dir)
	print "[fed] cleaning up…"
	for box in $FED_BOXES {
		for name in [talebox nginx] {
			kill_pidfile ($t | path join $"($box)/logs/($name).pid")
		}
	}
	weather_stop $"($t)/weather"
	sleep 300ms
	lane_release $t
}

# What's up on the lane, from the pid files and the routing table's ports.
export def "fed status" [--dir: string]: nothing -> table {
	let t = (fed_t $dir)
	let state = (fed_lane_state --dir $t)
	$FED_BOXES | each {|box|
		let ports = (fed_ports $box)
		# No nginx row for the Pi: it runs none, and an always-`false` row would
		# read as a door that died rather than one that never existed.
		let parts = if $box == $FED_PI_BOX { [talebox] } else { [talebox nginx] }
		$parts | each {|name|
				let f = $"($t)/($box)/logs/($name).pid"
				{
					box: $box
					who: ($state | get -o nodes | get -o $box | get -o name)
					name: $name
					pid: (pid_of $f)
					up: (pid_alive $f)
					port: (if $name == "nginx" { $ports.nginx } else { $ports.web })
				}
			}
		}
		| flatten
		# The weather shim's row, only on a lane that was raised with one — an
		# always-`false` row would read as a shim that died rather than one that
		# never existed.
		| append (if ($state | get -o weather) != null {
			let f = $"($t)/weather/tcima.pid"
			[{
				box: "weather"
				who: null
				name: "tcima"
				pid: (pid_of $f)
				up: (pid_alive $f)
				port: $state.weather.control
			}]
		} else { [] })
	}

# Tails the lane's logs. `fed logs north` for one box, no argument for all.
export def "fed logs" [box?: string, --dir: string] {
	let t = (fed_t $dir)
	let boxes = if ($box | is-empty) { $FED_BOXES } else { [$box] }
	let files = ($boxes | each {|n| glob $"($t)/($n)/logs/*.log" } | flatten)
	tail_logs $files $"under ($t)"
}

# What each box believes: `talebox doc show`, once per box, side by side. The
# first thing to run when the lane surprises you.
export def "fed doc" [box?: string, --dir: string] {
	let t = (fed_t $dir)
	let state = (fed_lane_state --dir $t)
	let profile = ($state | get -o profile | default "debug")
	for node in (if ($box | is-empty) { $FED_BOXES } else { [$box] }) {
		print $"── ($node) ────────────────────────────────────────────────────"
		print (fed_cli $profile doc show ...(fed_flags $t $node))
	}
}

# Is each box's replica current? `talebox status` per box, side by side — the
# merged `fed/*` view, which is the surface M1 asks that question with and the
# one `test fed` asserts on. `fed doc` is what a box *believes*; this is what
# it has *heard*.
export def "fed current" [box?: string, --dir: string] {
	let t = (fed_t $dir)
	let state = (fed_lane_state --dir $t)
	let profile = ($state | get -o profile | default "debug")
	let exe = (fed_exe $profile)
	for node in (if ($box | is-empty) { $FED_BOXES } else { [$box] }) {
		print $"── ($node) ────────────────────────────────────────────────────"
		with-env {DB_PATH_LOG: $"(fed_home $t $node)/vreji_db"} { ^$exe status }
	}
}

# ── what the assertions in `test fed` are made of ──────────────────────

# How long anything carried by the wire may take.
#
# A beacon rides a 20s cadence (`fed::BEACON_SECS`) and a doc converges by
# *delivery* on the next one: north re-reads the signed doc off disk on its
# own tick, and only hands it over when it hears south beacon an older epoch.
# Two independent 20s ticks, worst case, so anything under ~40s is a pass
# that would flake and anything over it is a real failure. 90s is that with
# room for a loaded CI box.
export def wire_round []: nothing -> duration { 90sec }

# Polls `check` until it answers true. Returns whether it did, so a caller
# can say what it was waiting for instead of just timing out.
export def fed_until [check: closure, --within: duration = 90sec, --every: duration = 2sec]: nothing -> bool {
	let deadline = ((date now) + $within)
	mut ok = (do $check)
	while (not $ok) and (date now) < $deadline {
		sleep $every
		$ok = (do $check)
	}
	$ok
}

# One box's talebox log, as lines.
#
# `talebox status` (below) is the right surface for anything the wire
# *observes*, and the lane uses it. What is left here is what has no column
# in the merged view and would need one invented to get it — a pen lost, a
# stage elected, a census refused — and only where the *walkthrough* is the
# thing under test. Those are log lines by design; see `vreji::fed`'s module
# docs on the two writers it deliberately does not have.
#
# **Not a substitute for a test.** "One connection per pair" and "the
# handshake refused a stranger" were greps here until `fed::tests` pinned
# both over real sockets in a second. A grep for a generic phrase is the
# trap `docs/testing.md` names, and a lane that re-proves what `cargo test`
# already did is minutes spent buying nothing.
export def fed_log [t: string, node: string]: nothing -> list<string> {
	let path = $"(fed_home $t $node)/logs/talebox.log"
	if not ($path | path exists) { return [] }
	open --raw $path | lines
}

# How many lines of a box's log match.
export def fed_log_count [t: string, node: string, pattern: string]: nothing -> int {
	fed_log $t $node | where {|l| $l | str contains $pattern } | length
}

# Every blob address one box's store holds, by name. The store fans out two
# bytes at a time (`pool::store::Store::path_of`), so the basenames are the
# addresses and the layout doesn't have to be known here.
export def fed_pool_addresses [t: string, node: string]: nothing -> list<string> {
	glob $"(fed_home $t $node)/pool/blobs/**/*"
	| where {|p| ($p | path type) == "file" }
	| each {|p| $p | path basename }
}

# One address this box's store really holds, or "" if the pool is empty.
#
# Needed because `[front].blob` only *authenticates* a pull it could answer:
# an address nobody holds is a 404 before anybody is asked who they are, and
# a 404 is exactly what a missing nginx location looks like. Asking for a
# blob the box has is what makes the 401 mean something.
export def fed_blob_address [t: string, node: string]: nothing -> string {
	fed_pool_addresses $t $node | get -o 0 | default ""
}

# A dataset's high-water on one box, or 0 if it has never heard of it.
export def fed_high [t: string, node: string, dataset: string]: nothing -> int {
	let path = $"(fed_home $t $node)/pool/heads/($dataset)/high.json"
	if not ($path | path exists) { return 0 }
	try { open $path | get -o seq | default 0 | into int } catch { 0 }
}

# Seals a file into one box's pool — a real head, signed by that box's box
# key, which is the thing the wire then carries.
export def fed_seal [t: string, node: string, dataset: string, text: string, --profile: string = "debug"] {
	# A dataset name is bare (`Heads::check_name`), so it is a legal file name.
	let path = $"($t)/ceremony/($dataset)-(random chars --length 6).txt"
	$text | save --force $path
	let k = (fed_keys $t)
	fed_cli $profile seal "--dataset" $dataset "--pool" $"(fed_home $t $node)/pool" "--k-family" $k.K_FAMILY "--k-node" $"(fed_home $t $node)/node.k" $path | ignore
}

# Winds one box's head for `dataset` back to `seq`, the way a restored backup
# or a rolled-back disk would: the newer head files go, the high-water goes
# with them. Nothing else on the box is touched, and the peer is not told.
export def fed_rollback [t: string, node: string, dataset: string, seq: int] {
	let dir = $"(fed_home $t $node)/pool/heads/($dataset)"
	for f in (glob $"($dir)/*.json" | where {|p| ($p | path basename) != "high.json" }) {
		let n = ($f | path basename | str replace ".json" "" | into int)
		if $n > $seq { rm -f $f }
	}
	let high = $"($dir)/high.json"
	let wound = (open $high | update seq $seq | to json -r)
	$wound | save --force $high
}

# ── the merged federation view: `talebox status` ───────────────────────

# **Is my replica current?** One box's merged `fed/*` view, as a record.
#
# The shape is `vreji::fed::Status`'s own serialization, on purpose: the
# command has a `--json` flag whose whole reason for existing is that a lane
# which parses a table is a lane that breaks on a wording change. If clap
# hasn't mounted the flag yet (`Cmd::Status` is still a unit variant in
# `slepau/talebox/src/main.rs`), the block is parsed into the same fields
# instead — so the day it is mounted, the `if` below goes and nothing that
# asserts on this has to move.
#
# `DB_PATH_LOG` is passed in the environment because the command reads it
# through a `lazy_static` and this shell's own points at the repo's dev log.
export def fed_status_of [t: string, node: string, --profile: string = "debug"]: nothing -> record {
	let exe = (fed_exe $profile)
	let log = $"(fed_home $t $node)/vreji_db"
	let json = (with-env {DB_PATH_LOG: $log} { ^$exe status "--json" | complete })
	if $json.exit_code == 0 {
		return (try { $json.stdout | from json } catch { fed_status_empty })
	}
	let text = (with-env {DB_PATH_LOG: $log} { ^$exe status | complete })
	if $text.exit_code != 0 {
		error make {msg: $"`talebox status` failed for ($node):\n($text.stdout)($text.stderr)"}
	}
	fed_status_parse $text.stdout
}

# A box that has never written a record. `run_args` says so in a sentence and
# exits 0, which is not a fault — so neither is this.
def fed_status_empty []: nothing -> record { {epoch: 0, build: "", seq: 0, peers: []} }

# `vreji::fed::Status`'s `Display`, back into its fields. Only the columns the
# lane asserts on; the verdict sentence is deliberately not one of them,
# because a wording nobody may change is a wording nobody will improve.
def fed_status_parse [block: string]: nothing -> record {
	let lines = ($block | lines)
	let head = ($lines | where {|l| $l | str starts-with "doc epoch " } | get -o 0 | default "")
	let num = {|s: string, re: string| $s | parse -r $re | get -o 0.n | default "0" | into int }
	# Peer rows are the ones carrying a head column; the header's says
	# "local head", so it is excluded by the word in front of it.
	let rows = ($lines | where {|l| ($l | str replace "local head" "" | str contains " head ") })
	{
		epoch: (do $num $head 'doc epoch (?<n>\d+)')
		build: ($head | parse -r 'build (?<b>\S+)' | get -o 0.b | default "")
		seq: (do $num $head 'local head (?<n>\d+)')
		peers: ($rows | each {|row|
			{
				node: ($row | str trim | split row " " | first)
				seq: (do $num $row 'head (?<n>\d+)')
				epoch: (do $num $row 'epoch (?<n>\d+)')
				down: ($row | str contains "down, silent")
				current: ($row | str contains " current ")
			}
		})
	}
}

# One box's row for a named peer, or null if it has never heard from it.
export def fed_peer [t: string, node: string, peer: string, --profile: string = "debug"]: nothing -> any {
	try { fed_status_of $t $node --profile $profile | get -o peers | default [] | where node == $peer | get -o 0 } catch { null }
}

# ── stopping and starting the halves of a box ──────────────────────────

# **The box dies.** Stops one node process and leaves its nginx standing, the
# way a dead node behind a live reverse proxy really looks: the door answers,
# with a 502.
export def "fed box down" [box: string, --dir: string] {
	let t = (fed_t $dir)
	kill_pidfile $"(fed_home $t $box)/logs/talebox.pid"
	# A SIGTERM'd node saves *and* seals before it goes, so "the pid is gone"
	# is not the same question as "the port is free". Wait for the port.
	if not (fed_until --within 30sec --every 500ms { not (fed_alive $box) }) {
		error make {msg: $"($box) is still answering on :((fed_ports $box).web) after a SIGTERM."}
	}
}

# …and comes back. Same environment, same pool, same node key: this is a
# reboot, not a new box.
export def "fed box up" [box: string, --dir: string] {
	let t = (fed_t $dir)
	let state = (fed_lane_state --dir $t)
	if $state == null {
		error make {msg: $"No lane at ($t) — `fed up` first."}
	}
	# The campsite has no pen of its own: its chunk writes the same bare
	# `chunk` every box does, and the record names north there.
	fed_spawn $t $box --profile $state.profile
	if not (fed_until --within 60sec --every 500ms { fed_alive $box }) {
		error make {msg: $"($box) never came back on :((fed_ports $box).web), see (fed_home $t $box)/logs/talebox.log"}
	}
}

# **The Pi arrives.** Starts the campsite box — already enrolled, already laid
# out, deliberately not started by `fed up`.
#
# One line, and worth a name: it is `fed box up` on one box, but *which* box
# and *when* are the whole of docs/talebox_plan.md walkthrough 5's first move.
# The Pi comes up at home, on the LAN, before it comes up at a campsite — the
# pin is signed while it can still hear the owner.
export def "fed pi up" [--dir: string] {
	fed box up $FED_PI_BOX --dir (fed_t $dir)
}

# …and it drives away for good. No `fed link down` twin: the Pi runs no nginx,
# so cutting the campsite off means dropping the *households'* doors.
export def "fed pi down" [--dir: string] {
	fed box down $FED_PI_BOX --dir (fed_t $dir)
}

# **The link drops.** Stops one household's nginx and leaves the box running.
#
# That is a link drop and not a box death because the doc advertises north's
# *nginx* address, so this is the only thing between south's dialer and
# north's `/fed/stream`. Both boxes keep serving their own LANs on their own
# `[web].port` throughout, which is the property walkthrough 3 is about.
export def "fed link down" [box: string, --dir: string] {
	let t = (fed_t $dir)
	kill_pidfile $"(fed_home $t $box)/logs/nginx.pid"
	if not (fed_until --within 30sec --every 500ms { not (fed_door_answers $box) }) {
		error make {msg: $"($box)'s door is still answering on :((fed_ports $box).nginx)."}
	}
}

# …and comes back up.
export def "fed link up" [box: string, --dir: string] {
	let t = (fed_t $dir)
	fed_nginx_start $t $box
	if not (fed_until --within 30sec --every 500ms { fed_door_answers $box }) {
		error make {msg: $"($box)'s door never came back on :((fed_ports $box).nginx)."}
	}
}

# The link's weather — *up but bad*, where `fed link down` is only *gone*.
# Wants a lane raised with `fed up --weather`; the record's `at` points at the
# shim there, so turning this dial degrades both planes (wire + blob) of
# one inter-household path at once, exactly as a bad uplink would.
#
#   fed weather                              # read the forecast
#   fed weather south_north storm            # the campsite hotspot
#   fed weather south_north silent           # the half-open router
#   fed weather north_south rain --to-client clear   # asymmetry, per direction
#   fed weather south_north clear            # …and the sky clears
export def "fed weather" [
	link?: string # south_north (the path south dials north by) or north_south
	profile?: string # clear|rain|storm|silent|refuse|flap — both directions
	--to-upstream: string # toward the door only
	--to-client: string # back toward the dialer only
	--dir: string
] {
	let t = (fed_t $dir)
	let state = (fed_lane_state --dir $t)
	let w = ($state | get -o weather)
	if $w == null {
		error make {msg: $"No weathered lane at ($t) — `fed up --weather` first."}
	}
	if ($link | is-empty) { return (weather_read $w.control) }
	mut body = {}
	if ($profile | is-not-empty) { $body = ($body | insert both $profile) }
	if ($to_upstream | is-not-empty) { $body = ($body | insert to_upstream $to_upstream) }
	if ($to_client | is-not-empty) { $body = ($body | insert to_client $to_client) }
	if ($body | is-empty) {
		error make {msg: "Say a profile: clear, rain, storm, silent, refuse or flap — or per direction with --to-upstream/--to-client."}
	}
	weather_set $w.control $link $body
}

# Is the household's nginx answering at all? *Any* status is a yes — the
# front server has no `/version` of its own, so a 404 from it is nginx
# saying "I'm here" just as clearly as a 200 would.
export def fed_door_answers [box: string]: nothing -> bool {
	(fed_req $"http://127.0.0.1:((fed_ports $box).nginx)/version" --timeout 1sec).up
}

# `fed_req` and `fed_session` — asking a door a question and keeping the
# answer — live in stack.nu now: they're door primitives, not fed-specific,
# and `stack up --seed` shares them (docs/dedup_2026-08-30.md 2.9).

# ── moving a pen ───────────────────────────────────────────────────────

# `talebox doc checkout <dataset> --to <node>` run on one box, with the
# refusal kept rather than raised: a flip the ceremony declines is the
# assertion in two of the four walkthroughs, not an accident.
export def fed_checkout [
	t: string
	node: string # the box the ceremony is run on
	dataset: string
	to: string # the node taking the pen, by its quint
	--dead
	--dry-run
	--profile: string = "debug"
]: nothing -> record {
	let exe = (fed_exe $profile)
	mut args = [doc checkout $dataset "--to" $to] | append (fed_flags $t $node)
	if $dead { $args = ($args | append "--dead") }
	if $dry_run { $args = ($args | append "--dry-run") }
	let r = (^$exe ...$args | complete)
	{ok: ($r.exit_code == 0), out: $"($r.stdout)($r.stderr)"}
}

# Who the record in force at `node` says owns `dataset`: its effective
# `write`, read back through `doc show --body` — the surface a human signs — so
# a box whose record says something else fails here. `member` and `root` name
# nobody in particular; only a single box name is a pen.
export def fed_owner [t: string, node: string, dataset: string, --profile: string = "debug"]: nothing -> string {
	let body = (fed_body $t $node --profile $profile)
	let write = ($body | get -o datasets | default {} | get -o $dataset | default {} | get -o write)
	if (($write | describe) == "string") and ($write not-in [member root]) { return $write }
	if (($write | describe) == "list") and (($write | length) == 1) { return ($write | get 0) }
	""
}

# ── pinning a dataset onto a box ──────────────────────────────────

# What the record in force at `node` says the box `of` pins: a list of bare
# dataset names (`BoxEntry.pin`; the closure is implied and never travels).
export def fed_pins [t: string, node: string, of: string, --profile: string = "debug"]: nothing -> list {
	fed_body $t $node --profile $profile
	| get -o boxes | default {}
	| get -o $of | default {}
	| get -o pin | default []
}

# **Pins a dataset onto a box: one `pin = […]` line, signed.**
#
# There is no `talebox doc pin`. `DocCmd` (slepau/talebox/src/doc.rs) is
# show/init/sign/push/checkout, and `BoxEntry.pin` is an ordinary field of the
# body — so a human writes this with `doc show --body`, one line, `doc sign
# --file`, and so does the lane. `fed_checkout` is the counterexample and the
# contrast worth keeping: moving a *pen* got a verb because it can split a
# brain; adding a copy cannot.
#
# A line-level edit of the body's own text rather than a re-serialization of
# the parsed record, because the walkthroughs leave `[datasets.*]` lines
# behind and a round-trip through `to toml` is a chance to reorder or drop
# one. The insert goes right under the box's table header, which is valid
# wherever that table's other keys sit.
export def fed_pin [
	t: string
	node: string # the box the ceremony is run on — it needs the root key
	on: string # the box taking the pin, by its quint
	dataset: string
	--profile: string = "debug"
]: nothing -> record {
	let body = (fed_cli $profile doc show "--body" ...(fed_flags $t $node))
	let header = $"[boxes.($on)]"
	if not ($body | str contains $header) {
		error make {msg: $"The record in force at ($node) has no ($header) to pin onto."}
	}
	# Refused off the *parsed* body, not its text: the body prints every
	# box's `pin`, `[]` when empty, so "contains a pin line" stopped meaning
	# "already pinned" the day it started doing that.
	if ((fed_pins $t $node $on --profile $profile) | is-not-empty) {
		error make {msg: $"($on) is already pinned in the record at ($node); amending a pin isn't what this writes."}
	}
	let line = $"pin = [\"($dataset)\"]"
	# Replace the empty `pin = []` inside `on`'s own table — a second `pin`
	# key in one table is a TOML error — and only fall back to inserting under
	# the header for an older body that never printed one.
	mut rewritten = []
	mut table = ""
	mut replaced = false
	for l in ($body | lines) {
		let trimmed = ($l | str trim)
		if ($trimmed | str starts-with "[") { $table = $trimmed }
		if $table == $header and ($trimmed | str starts-with "pin = ") {
			$rewritten = ($rewritten | append $line)
			$replaced = true
		} else {
			$rewritten = ($rewritten | append $l)
		}
	}
	if not $replaced {
		$rewritten = ($rewritten
			| each {|l| if ($l | str trim) == $header { [$l, $line] } else { [$l] } }
			| flatten)
	}
	let next = ($rewritten | str join "\n")
	let path = $"($t)/ceremony/pin-(random chars --length 6).toml"
	$next | save --force $path
	let exe = (fed_exe $profile)
	let r = (^$exe doc sign "--file" $path ...(fed_flags $t $node) | complete)
	{ok: ($r.exit_code == 0), out: $"($r.stdout)($r.stderr)", file: $path}
}

# **Is a pin's closure complete?** `{held, wanted, missing, complete}` — what
# `box` holds of what `owner` holds.
#
# Named for what walkthrough 5 needs and honest about what it can see. Nothing
# in the tree *reads* `BoxEntry.pin`: `heal::Plan::of` skips a `mobile` box by
# name (*pins hold, never count*), and no planner walks a dataset's references
# out to the media they embed. So there is no closure progress to read, and a
# manifest is a sealed blob a script could not walk anyway.
#
# What is observable is set difference over the two pools' addresses, which for
# a Pi whose pool exists only to hold one pin is exactly the question — and is
# what a pin planner would have to make true. `fed_missing` in scripts/test.nu
# asks the same shape between the two *counted* households, where it is M2's
# acceptance rather than a pin's.
export def fed_pin_closure [t: string, box: string, owner: string]: nothing -> record {
	let mine = (fed_pool_addresses $t $box)
	let theirs = (fed_pool_addresses $t $owner)
	let missing = ($theirs | where {|a| $a not-in $mine })
	{
		held: ($mine | length)
		wanted: ($theirs | length)
		missing: ($missing | length)
		complete: (($theirs | is-not-empty) and ($missing | is-empty))
	}
}

# ── the writes a shared stage is holding ──────────────────────────────

# Where a shared stage holds writes taken on an unreachable owner's behalf:
# chunk's `serve::stage_dir`, which is `<db dir>/stage/`. This lane's
# `CHUNK_DB_PATH` is `<home>/chunk.db.json`, so it is `<home>/stage` — and the
# path the box's own boot warning prints, which is what an assertion compares
# against rather than trusting this arithmetic.
export def fed_stage_dir [t: string, box: string]: nothing -> string {
	$"(fed_home $t $box)/stage"
}

# **What one box's stage journal still owes an owner**, as
# `[{user, op, resource, base}]`.
#
# `common::stage::StageJournal` is one `client::journal::Journal` per user, one
# JSON record per line, externally tagged — `{"Put": …}`, `{"Ack": …}`,
# `{"Durable": …}`, `{"Sealed": …}`. `journal::replay`'s rule is "last `Put`
# per op, minus every op an `Ack` or a `Durable` named", restated here because
# `talebox status` has no stage column: `vreji::fed::Status` reports epochs,
# heads and peers, and held-on-behalf writes are not among them. The day it
# grows one, this reader goes and the assertions move onto it.
#
# Depth is all the lane asserts on, so which of several `Put`s for one op
# survives doesn't matter here — hence `uniq-by op` rather than a replay.
export def fed_journal [t: string, box: string]: nothing -> list {
	glob $"(fed_stage_dir $t $box)/*.journal"
	| each {|path|
		let user = ($path | path basename | str replace ".journal" "")
		let records = (
			open --raw $path
			| lines
			| where {|l| ($l | str trim) | is-not-empty }
			| each {|l| try { $l | from json } catch { null } }
			| compact
		)
		let gone = (
			$records
			| each {|r|
				let acked = ($r | get -o Ack | get -o op)
				if ($acked | is-not-empty) { $acked } else { $r | get -o Durable | get -o op }
			}
			| compact
		)
		$records
		| each {|r| $r | get -o Put }
		| compact
		| uniq-by op
		| where {|e| $e.op not-in $gone }
		| each {|e| {user: $user, op: $e.op, resource: $e.resource, base: ($e | get -o base)} }
	}
	| flatten
}

# How many writes one box is holding for an owner it can't reach. Zero on every
# box a human never elected as a stage — and zero on a stage nothing has
# written to, which is not the same fact, so callers print it rather than
# asserting it means anything on its own.
export def fed_journal_depth [t: string, box: string]: nothing -> int {
	fed_journal $t $box | length
}

# **Does this box serve this note itself?** `/x/<id>` at one door, answered
# here rather than handed on: not a 307 (which is "ask the owner") and not a
# 5xx (which is "there is nothing behind this door").
#
# The campsite's promise in one request — a replica resolves the ids of the
# family it is holding, from a field with no signal — and the half of it a lane
# can ask without a session. `test fed` asks the *routing* half of the same
# question with `fed_req` and keeps the `Location`; this keeps the verdict.
export def fed_serves [door: string, id: string, --cookie: string = ""]: nothing -> bool {
	let r = if ($cookie | is-empty) {
		fed_req $"($door)/x/($id)"
	} else {
		fed_req $"($door)/x/($id)" --cookie $cookie
	}
	$r.up and $r.status != 307 and $r.status < 500
}
