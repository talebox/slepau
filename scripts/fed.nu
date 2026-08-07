#!/bin/nu

# **Two boxes, one family.** The `fed` lane: two `talebox` binaries with
# separate pools, separate DBs, separate node keys and different households,
# each behind its own nginx, joined into one placement doc by the real
# ceremony.
#
#   fed up                 # -> north on :8140, south on :8160
#   fed logs / fed status / fed doc / fed down
#   test fed               # …the same lane, with assertions (scripts/test.nu)
#
# It is `stack up`'s shape twice over — same `spawn_service`, same pid-file
# bookkeeping, same "everything under one directory so `fed down` can find it
# from another shell" — on the `fed_north` and `fed_south` lanes of
# config/routes.toml (+140 and +160).
#
# ## What makes it a federation and not two boxes
#
# | key | shared? | why |
# |---|---|---|
# | `K_FAMILY` | shared | the family key **seals**; two of them and south can't read north's blobs |
# | `K_ROOT` / `K_ROOT_PUB` | shared | the root key **signs the doc**; a doc signed under another root is a stranger's |
# | `K_SECRET`/`K_PUBLIC`/`K_PRIVATE` | shared | one family, one session: a token minted at north verifies at south |
# | `K_NODE` | **per node** | the node key **signs heads** and proves the box on the wire; two nodes sharing one are one node with two addresses, and `Doc::check` refuses the doc outright |
# | `POOL_HOUSEHOLD` | **per node** | the unit `spread` counts — same household and `copies:2 × households` can never be satisfied |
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
# 2. `talebox doc init --household south` on south's pool, **with the same
#    root key**. Mints south's node key and signs its own epoch-1 doc. This
#    step exists to get south's `node_pk` out of the tool that owns it; the
#    doc it writes is replaced two steps later.
# 3. `talebox doc show --body` on both — the signed TOML, which is the thing
#    you redirect, edit, and hand back to `doc sign --file`.
# 4. The edit: one body naming both nodes, north keeping `addrs` and south
#    having none, so `fed::should_dial` sends south out to north and exactly
#    one connection exists per pair.
# 5. `talebox doc sign --file join.toml` on north → epoch 2.
# 6. `talebox doc push` on north, then the delivery it names: copy north's
#    `fed/doc.json` into south's `fed/`. `push` has no wire to hand a doc to
#    *yet* (see `deliver` in slepau/talebox/src/doc.rs), and it says so — so
#    the lane does what it says, and both boxes boot already enrolled.
#
# Only after that do the processes start, because the handshake is checked
# against the doc: a south that isn't in north's doc is refused at the door,
# and a north that isn't in south's is refused right back. **The join is
# out-of-band by construction; everything after it is on the wire.**

use env.nu *
use nginx.nu *
use stack.nu [spawn_service, pid_alive, pid_of]

# Where the lane lives unless told otherwise.
export def fed_dir []: nothing -> string { $env.PWD | path join ".tmp/fed" }

# The two boxes, in the one order everything iterates them: north first,
# because north holds the pen.
export const FED_NODES = [north south]

# The third name in the doc, which is not a box this lane runs: the camping
# trip's Pi, mobile and address-less. It exists so the lane can ask two
# questions of a real doc that two addressed boxes cannot answer — see
# `fed_join_body`. Nothing dials it, nothing spawns it, and `placement_nodes()`
# refuses to count it.
export const FED_PI = "ridif"

# Its node key. A constant and not a mint: no process ever holds the secret
# half, because nothing ever has to prove it is this node. It only has to be
# 32 valid bytes and distinct from the two real ones (`Doc::check` refuses a
# shared key, and nothing checks a name against its key).
export const FED_PI_PK = "9d1f7c0a4b6e2d8f35a07194c3be5028d6f4917ab2c05e83716d4faa09c2b3e5"

# A node's lane in config/routes.toml. `north` -> `fed_north`.
export def fed_lane [node: string]: nothing -> string { $"fed_($node)" }

# A node's ports: `{web: 4140, auth: 4141, …, nginx: 8140}`.
export def fed_ports [node: string]: nothing -> record { route_ports (fed_lane $node) }

# The keys the whole family shares, all under `<t>/keys` — never the repo's
# real `keys/`, which config/dev.toml would otherwise point them at.
export def fed_keys [t: string]: nothing -> record {
	{
		K_FAMILY: $"($t)/keys/family.k"
		K_ROOT: $"($t)/keys/root.k"
		K_ROOT_PUB: $"($t)/keys/root.pub"
		K_SECRET: $"($t)/keys/secret.k"
		K_PUBLIC: $"($t)/keys/public.k"
		K_PRIVATE: $"($t)/keys/private.k"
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
#
# `name` is the box's one quint in the doc, known only after the ceremony has
# run — see `CHUNK_POOL_DATASET` below for the one thing it buys.
export def fed_env [t: string, node: string, name?: string]: nothing -> record {
	let root = $env.PWD
	let home = (fed_home $t $node)
	let ports = (fed_ports $node)
	mut e = (fed_keys $t) | merge {
		K_NODE: $"($home)/node.k"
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
	for name in [auth chunk media vreji] {
		let p = ($name | str uppercase)
		let port = ($ports | get $name)
		$e = ($e | merge {
			$"($p)_SOCKET": $"127.0.0.1:($port)"
			$"($p)_URL": $"http://localhost:($port)"
		})
		# vreji has no db of its own; its records are sonnerie's
		if $name != "vreji" {
			$e = ($e | merge {
				$"($p)_DB_PATH": $"($home)/($name).db.json"
				$"($p)_CACHE_PATH": $"($home)/($name).cache.json"
				$"($p)_DB_BACKUP_FOLDER": $"($home)/($name)_back"
			})
		}
	}
	# **chunk's pen has a prefix here, and a chapter-2 box's does not.**
	#
	# Ownership follows the prefix (`common::federation::Doc::owner_of`): the
	# bare `chunk` a chapter-2 pool seals into is owned by nobody, every box
	# may write it, and `talebox doc checkout` refuses it with "there is no pen
	# to move". So the failure walkthroughs would have nothing to flip. The
	# plan's open question — *when* does a chapter-2 pool's datasets adopt the
	# prefix — is answered provisionally with "at first join" and no migration
	# does it yet, so the lane does it in the environment, which is exactly the
	# knob a real migration would end up turning.
	#
	# Only chunk. `auth` is the one deliberately global unprefixed dataset and
	# must stay that way, or a box would fence itself out of its own logins.
	if ($name | is-not-empty) {
		$e = ($e | merge {CHUNK_POOL_DATASET: $"($name)/chunk"})
	}
	$e | merge {
		MEDIA_MEDIA_FOLDER: $"($home)/media"
		MEDIA_CACHE_FOLDER: $"($home)/media_cache"
	}
}

# One box's node process, in the background, with its log **appended** to.
#
# Not `stack.nu`'s `spawn_service`, which truncates: the walkthroughs stop and
# start boxes on purpose, and a log that begins again on every boot throws
# away the line that says why the box came back different. One box, one story.
def fed_spawn [t: string, node: string, name: string, --profile: string = "debug"] {
	let home = (fed_home $t $node)
	let exe = ($env.PWD | path join $"target/($profile)/talebox")
	mkdir $"($home)/logs"
	with-env (fed_env $t $node $name) {
		^sh -c $"nohup '($exe)' >> '($home)/logs/talebox.log' 2>&1 & echo \$! > '($home)/logs/talebox.pid'"
	}
}

# One box's nginx — the household's front door, and the address the doc
# advertises for north, which is what makes stopping it a *link* drop rather
# than a box death.
def fed_nginx_start [t: string, node: string] {
	let home = (fed_home $t $node)
	# The rendered nginx.conf names no `pid`: the compiled default is
	# /run/nginx.pid, which needs root.
	^nginx -p $home -c nginx.conf -g "pid logs/nginx.pid;"
}

# `talebox <args>`, in the foreground, with its output captured, and a
# non-zero exit turned into a nushell error. Every ceremony step goes through
# here so a refusal stops the lane where it happened rather than showing up
# forty seconds later as "the doc never arrived".
def fed_cli [profile: string, ...args: string]: nothing -> string {
	let exe = ($env.PWD | path join $"target/($profile)/talebox")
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

# The one node this box calls itself in the doc — one quint, and the first
# quint of every id it mints.
def fed_name [body: record]: nothing -> string { $body.nodes | columns | first }

# The join: one signed body naming both boxes.
#
# North keeps an address and south has none, which is not a detail — it is
# what `fed::should_dial` reads. A peer with no `addrs` cannot be dialed, a
# node with no `addrs` of its own dials everyone, so south dials north and
# north only ever accepts. One connection per pair, decided by the doc.
def fed_join_body [north: record, south: record, addr: string]: nothing -> string {
	let n = (fed_name $north)
	let s = (fed_name $south)
	let south_addr = $"http://127.0.0.1:((fed_ports 'south').nginx)"
	# `epoch` is required to be non-zero by `Doc::check` and is then
	# overwritten by `Fed::sign` with `seen + 1`; `format` is stamped by the
	# same call, so it is deliberately not written here (this file would
	# otherwise pin a version number it has no business knowing).
	[
		"# The join, epoch 2: two boxes, two households, one family."
		"epoch = 1"
		""
		$"[nodes.($n)]"
		$"addrs = [\"($addr)\"]"
		$"node_pk = \"($north.nodes | get $n | get node_pk)\""
		$"household = \"($north.nodes | get $n | get household)\""
		'caps = ["member", "root"]'
		"weight = 1"
		""
		$"[nodes.($s)]"
		# Both boxes list one, and `fed::should_dial`'s `me < peer` tiebreak
		# still leaves exactly one dial per pair (asserted in M1). South needs
		# an address anyway for a reason the wire doesn't care about: the blob
		# plane is HTTP, so a `Placer` at north pushes its claim to *this*
		# address. With `addrs = []` south is a household the pool can never
		# place a copy in, and `copies = 2` below could never be satisfied.
		$"addrs = [\"($south_addr)\"]"
		$"node_pk = \"($south.nodes | get $s | get node_pk)\""
		$"household = \"($south.nodes | get $s | get household)\""
		'caps = ["member"]'
		"weight = 1"
		""
		$"[nodes.($FED_PI)]"
		"# The camping-trip Pi (docs/talebox_plan.md, walkthrough 5): mobile, and"
		"# so with no address anybody could dial even at home. It is here to keep"
		"# two properties honest that two addressed boxes cannot show on their own:"
		"# an owner the doc gives no address for is served from a replica rather"
		"# than 307'd at a box nobody can reach, and a `mobile` node is excluded"
		"# from `placement_nodes()` entirely — pins hold, never count — so `copies`"
		"# below still means the two real households and not three."
		"addrs = []"
		$"node_pk = \"($FED_PI_PK)\""
		'household = "campsite"'
		'caps = ["member", "mobile"]'
		"weight = 1"
		""
		"[policy.default]"
		"# Two households exist precisely so this can be satisfied. The Pi is a"
		"# third household and deliberately doesn't help: it is driving away."
		"copies = 2"
		'spread = "households"'
		'keep = "90d,12m"'
		""
	] | str join "\n"
}

# Runs the join ceremony against two empty directories and returns
# `{north: <quint>, south: <quint>, epoch: 2, addr: <north's door>}`.
export def "fed join" [
	--dir: string # the lane's home (default .tmp/fed)
	--profile: string = "debug"
]: nothing -> record {
	let t = ($dir | default (fed_dir) | path expand)
	let addr = $"http://127.0.0.1:((fed_ports 'north').nginx)"
	# Self-contained, so the ceremony can be run against a bare directory
	# without `fed up` having laid one out first.
	mkdir $"($t)/keys" $"($t)/ceremony" ...($FED_NODES | each {|n| fed_home $t $n })

	# 1 + 2 — each box writes its own epoch-1 doc, under one root key.
	for node in $FED_NODES {
		fed_cli $profile doc init ...(fed_flags $t $node) "--household" $node | ignore
	}
	# 3 — the signed bodies, out of the tool that owns them.
	let north = (fed_body $t north --profile $profile)
	let south = (fed_body $t south --profile $profile)
	# 4 — the edit.
	let join = $"($t)/ceremony/join.toml"
	fed_join_body $north $south $addr | save --force $join
	# 5 — epoch+1, root key required.
	fed_cli $profile doc sign "--file" $join ...(fed_flags $t north) | ignore
	# 6 — push says who it would reach and how a peer takes it today; then
	# the lane does exactly that.
	fed_cli $profile doc push ...(fed_flags $t north) | ignore
	cp $"($t)/north/pool/fed/doc.json" $"($t)/south/pool/fed/doc.json"

	let epoch = (fed_epoch $t south --profile $profile)
	if $epoch < 2 {
		error make {msg: $"The join didn't take: south is at epoch ($epoch), expected 2. See ($t)/ceremony/join.toml."}
	}
	{north: (fed_name $north), south: (fed_name $south), epoch: $epoch, addr: $addr}
}

# Is the box's own listener answering right now? `/version` is the node's,
# not a slepau's, so it needs no dist and no db — which is what makes it the
# liveness check. Asked straight at `[web].port`, never through nginx, so a
# door that is down and a box that is down stay two different facts.
export def fed_alive [node: string]: nothing -> bool {
	let url = $"http://127.0.0.1:((fed_ports $node).web)/version"
	try { (http get --max-time 1sec $url | get -o name) == "talebox" } catch { false }
}

def fed_up_yet [node: string]: nothing -> bool {
	fed_until --within 30sec { fed_alive $node }
}

# Brings the whole lane up in the background and returns
# `{dir, profile, epoch, addr, nodes: {north: {…}, south: {…}}}`.
#
# Wipes the previous lane first: a cold start every time is the point, and a
# federation that only works on a directory it has already run in is a
# federation that only works once.
export def "fed up" [
	--dir: string # the lane's home (default .tmp/fed)
	--release
	--label: string = "fed"
]: nothing -> record {
	load_env_dev

	let root = $env.PWD
	let t = ($dir | default (fed_dir) | path expand)
	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }

	print $"[($label)] building the node binary…"
	cargo build ...$build_args --bin talebox --bin gen_key

	# Leftovers from an interrupted run would hold our ports.
	let taken = ($FED_NODES | each {|n| fed_ports $n | values } | flatten | uniq | each {|p| $"($p)/tcp" })
	do -i { ^fuser -k -TERM ...$taken out+err> /dev/null }
	sleep 300ms

	rm -rf $t
	# `fed join` lays out the rest; this one is needed before it, because
	# `gen_key` writes the family's PASETO keyring into it.
	mkdir $"($t)/keys"
	for node in $FED_NODES {
		let home = (fed_home $t $node)
		nginx render (fed_lane $node) --out $home --web $"($root)/web/dist" --media-dir $"($home)/media" --media-cache-dir $"($home)/media_cache" --quiet
		mkdir $"($home)/vreji_db" $"($home)/media" $"($home)/media_cache"
	}
	# One PASETO keyring for the family: a session minted at either door
	# verifies at the other, which is what "one family" means to a phone.
	with-env (fed_keys $t) { ^$"($root)/target/($profile)/gen_key" }
	print $"[($label)] keys + dirs ready"

	let doc = (fed join --dir $t --profile $profile)
	print $"[($label)] joined: north is '($doc.north)', south is '($doc.south)', doc epoch ($doc.epoch)"

	for node in $FED_NODES {
		fed_spawn $t $node ($doc | get $node) --profile $profile
		fed_nginx_start $t $node
	}
	print $"[($label)] two boxes spawned, checking liveness…"
	sleep 500ms

	for node in $FED_NODES {
		let home = (fed_home $t $node)
		for name in [talebox nginx] {
			if not (pid_alive $"($home)/logs/($name).pid") {
				fed down --dir $t
				error make {msg: $"($node)'s ($name) died on startup, see ($home)/logs/($name).log"}
			}
		}
	}
	for node in $FED_NODES {
		if not (fed_up_yet $node) {
			fed down --dir $t
			error make {msg: $"($node) never answered on :((fed_ports $node).web), see (fed_home $t $node)/logs/"}
		}
	}

	let lane = {
		dir: $t
		profile: $profile
		epoch: $doc.epoch
		addr: $doc.addr
		nodes: ($FED_NODES | reduce -f {} {|node, acc|
			$acc | insert $node {
				name: ($doc | get $node)
				household: $node
				home: (fed_home $t $node)
				ports: (fed_ports $node)
				door: $"http://127.0.0.1:((fed_ports $node).nginx)"
				node: $"http://127.0.0.1:((fed_ports $node).web)"
			}
		})
	}
	# On disk so `fed status`, `fed logs` and `test fed` can find the lane
	# from a different shell than the one that raised it.
	$lane | to json | save --force $"($t)/lane.json"

	print $"[($label)] north  ($doc.north)  ($lane.nodes.north.door)   logs: ($lane.nodes.north.home)/logs/"
	print $"[($label)] south  ($doc.south)  ($lane.nodes.south.door)   logs: ($lane.nodes.south.home)/logs/"
	print $"[($label)] beacons ride a 20s cadence, so the wire settles within (wire_round)."
	$lane
}

# The lane as `fed up` left it, or null.
export def fed_lane_state [--dir: string]: nothing -> any {
	let t = ($dir | default (fed_dir) | path expand)
	let path = $"($t)/lane.json"
	if not ($path | path exists) { return null }
	try { open $path } catch { null }
}

# Tears the lane down. Best-effort, like `stack down`: the pids are often
# already gone by the time we look.
export def "fed down" [--dir: string] {
	let t = ($dir | default (fed_dir) | path expand)
	print "[fed] cleaning up…"
	for node in $FED_NODES {
		for name in [talebox nginx] {
			let pidfile = ($t | path join $"($node)/logs/($name).pid")
			if ($pidfile | path exists) {
				do -i { ^kill (open $pidfile | into int) out+err> /dev/null }
			}
		}
	}
	sleep 300ms
}

# What's up on the lane, from the pid files and the routing table's ports.
export def "fed status" [--dir: string]: nothing -> table {
	let t = ($dir | default (fed_dir) | path expand)
	let state = (fed_lane_state --dir $t)
	$FED_NODES | each {|node|
		let ports = (fed_ports $node)
		[talebox nginx] | each {|name|
			let f = $"($t)/($node)/logs/($name).pid"
			{
				box: $node
				who: ($state | get -o nodes | get -o $node | get -o name)
				name: $name
				pid: (pid_of $f)
				up: (pid_alive $f)
				port: (if $name == "nginx" { $ports.nginx } else { $ports.web })
			}
		}
	} | flatten
}

# Tails the lane's logs. `fed logs north` for one box, no argument for both.
export def "fed logs" [box?: string, --dir: string] {
	let t = ($dir | default (fed_dir) | path expand)
	let boxes = if ($box | is-empty) { $FED_NODES } else { [$box] }
	let files = ($boxes | each {|n| glob $"($t)/($n)/logs/*.log" } | flatten)
	if ($files | is-empty) {
		print $"nothing running \(no logs under ($t)\)"
		return
	}
	^tail -n 40 -f ...$files
}

# What each box believes: `talebox doc show`, twice, side by side. The first
# thing to run when the lane surprises you.
export def "fed doc" [box?: string, --dir: string] {
	let t = ($dir | default (fed_dir) | path expand)
	let state = (fed_lane_state --dir $t)
	let profile = ($state | get -o profile | default "debug")
	for node in (if ($box | is-empty) { $FED_NODES } else { [$box] }) {
		print $"── ($node) ────────────────────────────────────────────────────"
		print (fed_cli $profile doc show ...(fed_flags $t $node))
	}
}

# Is each box's replica current? `talebox status` on both, side by side — the
# merged `fed/*` view, which is the surface M1 asks that question with and the
# one `test fed` asserts on. `fed doc` is what a box *believes*; this is what
# it has *heard*.
export def "fed current" [box?: string, --dir: string] {
	let t = ($dir | default (fed_dir) | path expand)
	let state = (fed_lane_state --dir $t)
	let profile = ($state | get -o profile | default "debug")
	let exe = ($env.PWD | path join $"target/($profile)/talebox")
	for node in (if ($box | is-empty) { $FED_NODES } else { [$box] }) {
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
# in the merged view and would need one invented to get it: a second
# connection dropped on sight, a peer refused at the door, a pen lost. Those
# are log lines by design — see `vreji::fed`'s module docs on the two writers
# it deliberately does not have.
export def fed_log [t: string, node: string]: nothing -> list<string> {
	let path = $"(fed_home $t $node)/logs/talebox.log"
	if not ($path | path exists) { return [] }
	open --raw $path | lines
}

# How many lines of a box's log match.
export def fed_log_count [t: string, node: string, pattern: string]: nothing -> int {
	fed_log $t $node | where {|l| $l | str contains $pattern } | length
}

# One address this box's store really holds, or "" if the pool is empty.
#
# Needed because `[front].blob` only *authenticates* a pull it could answer:
# an address nobody holds is a 404 before anybody is asked who they are, and
# a 404 is exactly what a missing nginx location looks like. Asking for a
# blob the box has is what makes the 401 mean something.
export def fed_blob_address [t: string, node: string]: nothing -> string {
	glob $"(fed_home $t $node)/pool/blobs/**/*"
	| where {|p| ($p | path type) == "file" }
	| get -o 0
	| default ""
	| path basename
}

# A dataset's high-water on one box, or 0 if it has never heard of it.
export def fed_high [t: string, node: string, dataset: string]: nothing -> int {
	let path = $"(fed_home $t $node)/pool/heads/($dataset)/high.json"
	if not ($path | path exists) { return 0 }
	try { open $path | get -o seq | default 0 | into int } catch { 0 }
}

# Seals a file into one box's pool — a real head, signed by that box's node
# key, which is the thing the wire then carries.
export def fed_seal [t: string, node: string, dataset: string, text: string, --profile: string = "debug"] {
	# `<quint>/chunk` is a legal dataset name and an illegal file name.
	let stem = ($dataset | str replace --all "/" "_")
	let path = $"($t)/ceremony/($stem)-(random chars --length 6).txt"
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
	let exe = ($env.PWD | path join $"target/($profile)/talebox")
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
	let t = ($dir | default (fed_dir) | path expand)
	let pidfile = $"(fed_home $t $box)/logs/talebox.pid"
	if ($pidfile | path exists) {
		do -i { ^kill (open $pidfile | into int) out+err> /dev/null }
	}
	# A SIGTERM'd node saves *and* seals before it goes, so "the pid is gone"
	# is not the same question as "the port is free". Wait for the port.
	if not (fed_until --within 30sec --every 500ms { not (fed_alive $box) }) {
		error make {msg: $"($box) is still answering on :((fed_ports $box).web) after a SIGTERM."}
	}
}

# …and comes back. Same environment, same pool, same node key: this is a
# reboot, not a new box.
export def "fed box up" [box: string, --dir: string] {
	let t = ($dir | default (fed_dir) | path expand)
	let state = (fed_lane_state --dir $t)
	if $state == null {
		error make {msg: $"No lane at ($t) — `fed up` first."}
	}
	fed_spawn $t $box ($state.nodes | get $box | get name) --profile $state.profile
	if not (fed_until --within 60sec --every 500ms { fed_alive $box }) {
		error make {msg: $"($box) never came back on :((fed_ports $box).web), see (fed_home $t $box)/logs/talebox.log"}
	}
}

# **The link drops.** Stops one household's nginx and leaves the box running.
#
# That is a link drop and not a box death because the doc advertises north's
# *nginx* address, so this is the only thing between south's dialer and
# north's `/fed/stream`. Both boxes keep serving their own LANs on their own
# `[web].port` throughout, which is the property walkthrough 3 is about.
export def "fed link down" [box: string, --dir: string] {
	let t = ($dir | default (fed_dir) | path expand)
	let pidfile = $"(fed_home $t $box)/logs/nginx.pid"
	if ($pidfile | path exists) {
		do -i { ^kill (open $pidfile | into int) out+err> /dev/null }
	}
	if not (fed_until --within 30sec --every 500ms { not (fed_door_answers $box) }) {
		error make {msg: $"($box)'s door is still answering on :((fed_ports $box).nginx)."}
	}
}

# …and comes back up.
export def "fed link up" [box: string, --dir: string] {
	let t = ($dir | default (fed_dir) | path expand)
	fed_nginx_start $t $box
	if not (fed_until --within 30sec --every 500ms { fed_door_answers $box }) {
		error make {msg: $"($box)'s door never came back on :((fed_ports $box).nginx)."}
	}
}

# Is the household's nginx answering at all? *Any* status is a yes — the
# front server has no `/version` of its own, so a 404 from it is nginx
# saying "I'm here" just as clearly as a 200 would.
export def fed_door_answers [box: string]: nothing -> bool {
	(fed_req $"http://127.0.0.1:((fed_ports $box).nginx)/version" --timeout 1sec).up
}

# ── asking a door a question and keeping the answer ────────────────────

# One request, one record: `{up, status, body, location, cookie}`.
#
# Errors are answers here, not exceptions — the whole point of most of these
# is which status came back, and a 409 that raised would be a check that
# couldn't be written. A door that isn't listening at all comes back
# `up: false`, which is itself walkthrough 2's question.
export def fed_req [
	url: string
	--method: string = "GET"
	--json: any # a record, sent as the body
	--cookie: string
	--timeout: duration = 5sec
]: nothing -> record {
	let headers = if ($cookie | is-empty) { {} } else { {cookie: $cookie} }
	try {
		let r = match $method {
			"GET" => (http get --full --allow-errors --redirect-mode manual --max-time $timeout --headers $headers $url)
			"POST" => (http post --full --allow-errors --redirect-mode manual --max-time $timeout --headers $headers --content-type "application/json" $url ($json | default {} | to json -r))
			"PUT" => (http put --full --allow-errors --redirect-mode manual --max-time $timeout --headers $headers --content-type "application/json" $url ($json | default {} | to json -r))
			_ => { error make {msg: $"fed_req doesn't know the method '($method)'"} }
		}
		let hdrs = ($r.headers.response | each {|h| {name: ($h.name | str lowercase), value: $h.value} })
		{
			up: true
			status: $r.status
			# Always a string: nushell parses a json body into a record, and
			# an assertion that wants to say "the refusal named the new owner"
			# should not have to care which one it got.
			body: (fed_text $r.body)
			location: ($hdrs | where name == "location" | get -o 0.value | default "")
			cookie: ($hdrs | where name == "set-cookie" | get -o 0.value | default "")
		}
	} catch {|e|
		{up: false, status: 0, body: ($e.msg? | default ""), location: "", cookie: ""}
	}
}

def fed_text [body: any]: nothing -> string {
	if ($body | describe | str starts-with "string") { return $body }
	try { $body | to json -r } catch { "" }
}

# Registers the box's first user — which auth promotes to super admin and
# gives a Default site with `hosts = ["any"]` — and logs it in. Returns the
# `auth=…` cookie, or "" if either step refused.
export def fed_session [door: string, user: string, pass: string]: nothing -> string {
	fed_req $"($door)/auth/register" --method POST --json {user: $user, pass: $pass} | ignore
	let login = (fed_req $"($door)/login?admin=true" --method POST --json {user: $user, pass: $pass})
	if not $login.up or $login.status != 200 { return "" }
	# Just the `name=value` pair; the Domain the mint stamped is the door's ip
	# and would keep the cookie from ever being sent to the other household —
	# which is the whole thing under test.
	$login.cookie | split row ";" | first | str trim
}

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
	let exe = ($env.PWD | path join $"target/($profile)/talebox")
	mut args = [doc checkout $dataset "--to" $to] | append (fed_flags $t $node)
	if $dead { $args = ($args | append "--dead") }
	if $dry_run { $args = ($args | append "--dry-run") }
	let r = (^$exe ...$args | complete)
	{ok: ($r.exit_code == 0), out: $"($r.stdout)($r.stderr)"}
}

# Who the doc in force at `node` says owns `dataset`. The exception table
# first and the prefix rule after it — read back through `doc show`, the
# surface a human uses, so a box whose report lies fails here.
export def fed_owner [t: string, node: string, dataset: string, --profile: string = "debug"]: nothing -> string {
	let body = (fed_body $t $node --profile $profile)
	let exception = ($body | get -o datasets | default {} | get -o $dataset | get -o owner)
	if ($exception | is-not-empty) { return $exception }
	# No exception: ownership follows the prefix, and a name with no prefix is
	# owned by nobody in particular.
	let prefix = (if ($dataset | str contains "/") { $dataset | split row "/" | first } else { "" })
	if ($prefix | is-not-empty) and ($prefix in ($body.nodes | columns)) { $prefix } else { "" }
}
