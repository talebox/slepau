#!/bin/nu

# Lane leases — one shift, one suite, exclusive.
#
# Every lane in `config/routes.toml` is a fixed set of ports, so two agents
# running the same suite on one machine collided by construction: the second
# box's bind failed, or — worse — half of one run landed in the other's db.
# A lease fixes that without giving up the table: a run takes a *shift*
# (`TALEBOX_LANE_SHIFT`), every port it derives moves by that shift
# (`lane_offset`/`route_ports`/`nginx render`), and no second run can take
# the same shift while this one lives.
#
# The registry is machine-global (`/tmp/talebox-lanes-<user>`, like the
# test-port blocks in `common::test_env`: two checkouts on one box share
# ports, so they must share the registry). A shift is claimed with `mkdir`,
# which is atomic; a claim whose shell died *and* whose lane left no live
# pid files is stolen by renaming its directory aside first — only one
# process can win a rename — so two stealers can never both walk away
# thinking they own it.
#
# Shift 0 is tried first, so a single run keeps the familiar 8123/8140/8160
# doors; the rest step by 200, which clears the widest lane family (the fed
# lane spans 190 ports) and stays under 13000 — below the tests' 15000+ port
# blocks (`common::test_env::free_port`).

use nginx.nu [route_ports]
use weather.nu [weather_ports]

# Is this pid alive? `kill -0` asks without signalling. The one liveness
# test the registry trusts.
export def pid_running [pid: int]: nothing -> bool {
	(do -i { ^kill -0 $pid } | complete | get exit_code) == 0
}

# Is the process a pid file names alive? An unreadable file reads as dead,
# like `stack.nu`'s `pid_alive`.
def pidfile_running [file: string]: nothing -> bool {
	let pid = (try { open --raw $file | str trim | into int } catch { null })
	if $pid == null { false } else { pid_running $pid }
}

# Where the registry lives: `/tmp` directly — a per-shell `TMPDIR` would
# give two processes different registries and quietly bring the collision
# back — and one folder per user, whose files belong to their creator.
export def lease_root []: nothing -> string {
	let user = ($env | get -o USER | default "shared")
	$"/tmp/talebox-lanes-($user)"
}

# The lane home a shift names. Shift 0 keeps the familiar paths
# (`.tmp/e2e`, `.tmp/fed`); every other shift gets a subdirectory beside
# them, so parallel runs never share a db, a pool, a log or a pid file.
export def lease_home [base: string, shift: int]: nothing -> string {
	if $shift == 0 { $base } else { $base | path join ($shift | into string) }
}

# Any live pid file under a home? The registry's pid is the *shell* that
# started the lane — gone the second a `nu -c 'stack up'` returns, while
# the box it raised runs on — so the lane's own pid files are what says
# whether a shift is really idle.
export def lease_home_live [home: string]: nothing -> bool {
	if ($home | is-empty) or (not ($home | path exists)) { return false }
	glob $"($home)/**/*.pid" | any {|f| pidfile_running $f }
}

# The shifts a suite may take, in the order it tries them.
def shift_candidates []: nothing -> list<int> {
	0..20 | each {|i| if $i == 0 { 0 } else { 800 + $i * 200 } }
}

# Every port a shift would put on loopback for the lanes the suite raises —
# plus the weather twins, which sit at +5/+9 of each door.
def lease_ports [lanes: list<string>, shift: int, weather: bool]: nothing -> list<int> {
	mut ports = ($lanes | each {|l| (route_ports $l --shift $shift) | values } | flatten)
	if $weather {
		for l in $lanes {
			$ports = ($ports | append ((weather_ports (route_ports $l --shift $shift).nginx) | values))
		}
	}
	$ports | uniq
}

# Every loopback port someone is listening on, or an empty list when `ss`
# cannot answer — then the lease's exclusivity is the only check, which is
# all we promise against non-talebox squatters anyway.
def listening_ports []: nothing -> list<int> {
	let r = (do -i { ^ss -H -ltn } | complete)
	if $r.exit_code != 0 { return [] }
	$r.stdout | lines | each {|line|
		let parts = ($line | split row --regex '\s+' | where {|p| $p != "" })
		if ($parts | length) >= 4 {
			try { $parts | get 3 | split row ':' | last | into int } catch { null }
		} else { null }
	} | compact | uniq
}

# Claims one shift: exclusive `mkdir`, stale entries stolen by rename.
def lease_claim [shift: int, suite: string, home: string, token: string, lanes: list<string>]: nothing -> bool {
	let dir = $"((lease_root))/($shift)"
	if ($dir | path exists) {
		let owner = (try { open $"($dir)/owner.json" } catch { null })
		let stale = if $owner == null {
			true
		} else {
			(not (pid_running $owner.pid)) and (not (lease_home_live $owner.home))
		}
		if not $stale { return false }
		let tomb = $"($dir).stale-($nu.pid)"
		try { ^mv $dir $tomb out+err> /dev/null } catch { return false }
		rm -rf $tomb
	}
	try { ^mkdir $dir out+err> /dev/null } catch { return false }
	{
		shift: $shift
		suite: $suite
		home: $home
		token: $token
		lane: ($lanes | first)
		lanes: $lanes
		pid: $nu.pid
		started: (date now | into int)
	} | save -f $"($dir)/owner.json"
	true
}

# Leases a shift for a suite, or returns the shift an outer suite already
# holds (`TALEBOX_LANE_SHIFT` in the environment — the nested call).
export def lane_lease [
	suite: string
	base: string
	lanes: list<string>
	--weather
]: nothing -> any {
	let inherited = ($env | get -o TALEBOX_LANE_SHIFT | default "")
	if ($inherited | is-not-empty) {
		let shift = ($inherited | into int)
		return {
			shift: $shift
			suite: $suite
			home: (lease_home $base $shift)
			token: ""
			owned: false
			lane: ($lanes | first)
			lanes: $lanes
		}
	}
	let listening = (listening_ports)
	^mkdir -p (lease_root) out+err> /dev/null
	let token = $"($suite)-($nu.pid)-((random int 0..999999))"
	for shift in (shift_candidates) {
		let busy = (lease_ports $lanes $shift $weather | where {|p| $p in $listening })
		if not ($busy | is-empty) { continue }
		let home = (lease_home $base $shift)
		if (lease_claim $shift $suite $home $token $lanes) {
			return {
				shift: $shift
				suite: $suite
				home: $home
				token: $token
				owned: true
				lane: ($lanes | first)
				lanes: $lanes
			}
		}
	}
	error make {msg: "every lane shift is taken or its ports are busy — `dev down --all` clears leftovers, or pin TALEBOX_LANE_SHIFT yourself"}
}

# The home an explicit `--dir` really means: itself when a lane answers
# there, otherwise the newest live lease under it — a shifted run's home is
# a subdirectory of the base the caller named, and `stack down --dir
# .tmp/e2e` should find the run, not an empty base.
export def lease_resolve [dir: string]: nothing -> string {
	let t = ($dir | path expand)
	let live = (lane_leases | where {|l| $l.live })
	# A live lease exactly here (shift 0)?
	let here = ($live | where {|l| (($l.home | path expand) == $t) })
	if not ($here | is-empty) { return $t }
	# A lane here with no registry entry: an inherited shift, or one raised
	# before leases existed. A stack keeps its pid files at `logs/`; a fed
	# base is caught by the `here` check above (its registry home is the
	# base itself), so this stays one level deep and can't mistake the shift
	# subdirectory for the base.
	let own = (glob $"($t)/logs/*.pid")
	if ($own | any {|f| pidfile_running $f }) { return $t }
	let under = ($live | where {|l| (($l.home | path expand) | str starts-with $"($t)/") })
	if ($under | is-empty) { return $t }
	($under | sort-by started | last | get home | path expand)
}

# Writes the lease inside the home, once the home exists (a lane wipes its
# directory after leasing). `stack down`/`fed down` read it to find the
# registry entry from a different shell than the one that raised the lane.
export def lease_mark [home: string, lease: record] {
	{
		shift: $lease.shift
		suite: $lease.suite
		token: $lease.token
		pid: $nu.pid
		started: (date now | into int)
	} | save -f $"($home)/lease.json"
}

# Gives the shift back: removes the registry entry when the token is ours,
# and the marker either way. Safe on a home with no lease.
export def lane_release [home: string] {
	let marker = $"($home)/lease.json"
	if not ($marker | path exists) { return }
	let m = (try { open $marker } catch { null })
	let token = if $m == null { "" } else { $m | get -o token | default "" }
	if ($token | is-not-empty) {
		let dir = $"((lease_root))/($m.shift)"
		let owner = (try { open $"($dir)/owner.json" } catch { null })
		if $owner != null and (($owner | get -o token) == $token) { rm -rf $dir }
	}
	rm -f $marker
}

# Removes a registry entry by token — for `dev down --all`, whose kills are
# the ground truth and whose homes may already be gone. A re-claimed shift
# has a different token and is left alone.
export def lane_forget [lease: record] {
	let dir = $"((lease_root))/($lease.shift)"
	let owner = (try { open $"($dir)/owner.json" } catch { null })
	if $owner != null and (($owner | get -o token) == ($lease | get -o token)) {
		rm -rf $dir
	}
}

# Every registered shift, live or stale. `live` means the shell or one of
# the lane's processes is still there.
export def lane_leases []: nothing -> any {
	let root = (lease_root)
	if not ($root | path exists) { return [] }
	glob $"($root)/*/owner.json" | each {|f|
		let o = (try { open $f } catch { null })
		if $o == null { null } else {
			$o | merge {live: ((pid_running $o.pid) or (lease_home_live $o.home))}
		}
	} | compact
}
