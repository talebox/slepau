#!/bin/nu

# What `test drill` is made of — the way `fed.nu` holds what `test fed` is
# made of. Three kinds of thing live here:
#
# - **the corpus**: a library-shaped folder tree, generated, or a real one
#   the owner points at with `--from`;
# - **the doors**: the questions the lane asks the running box (the
#   have-protocol, the safety screen), and the dacru binary it drives;
# - **the readers**: the little parsers that turn what an ingest leaves
#   behind — a manifest, a receipt, a blob store — into sets a check can
#   compare. The whole drill is one comparison: every file on disk is
#   either carried or written down, and the node holds what was carried.

use env.nu *
use stack.nu [fed_req]

# ── the numbers, spelled the way dacru spells them ──────────────────────
#
# The lane's lines sit next to dacru's own in one transcript, so "611.2MB"
# has to mean the same thing in both. dacru counts in thousands
# (`ingest::fmt_bytes`), not in 1024s.

export def drill_bytes [b: int]: nothing -> string {
	mut v = ($b | into float)
	mut u = 0
	let units = [B KB MB GB TB]
	while $v >= 1000.0 and $u < 4 {
		$v = ($v / 1000.0)
		$u = $u + 1
	}
	if $u == 0 { $"($b)B" } else { $"($v | math round --precision 1)($units | get $u)" }
}

# "1 folder" / "3 folders" — a detail line never says "folder(s)".
export def drill_n [count: int, one: string, many: string]: nothing -> string {
	$"(drill_count $count) (if $count == 1 { $one } else { $many })"
}

export def drill_count [n: int]: nothing -> string {
	let s = ($n | into string)
	let len = ($s | str length)
	($s | split chars | enumerate
		| each {|c| if $c.index > 0 and (($len - $c.index) mod 3) == 0 { $",($c.item)" } else { $c.item } }
		| str join "")
}

# `3m12s` — the register the drill's verdict line is written in. Nushell's
# own duration spells out "3min 12sec 345ms", which is three numbers where
# a person wants one.
export def drill_took [d: duration]: nothing -> string {
	let secs = ($d / 1sec | into int)
	if $secs < 60 { $"($secs)s" } else { $"($secs // 60)m($secs mod 60)s" }
}

# ── the corpus ──────────────────────────────────────────────────────────

# What a generated photo looks like from the outside: JPEG magic over
# random bytes. `file` calls it a photo, no two hash alike, and nothing
# pretends it is a real picture — the drill says "generated" in its own
# output for exactly this reason.
const JPEG_HEAD = 0x[FF D8 FF E0 00 10 4A 46 49 46 00 01 01 00 00 01 00 01 00 00]
const JPEG_TAIL = 0x[FF D9]

# One file of `size` bytes that hashes like nothing else in the corpus.
def write_photo [path: string, size: filesize] {
	let body = ([(($size | into int) - 22) 1] | math max)
	($JPEG_HEAD ++ (random binary $body) ++ $JPEG_TAIL) | save -f $path
}

# The size ladder a photo folder actually has: a screenshot next to a
# phone burst next to something off a real camera. Averaged below to
# decide how many photos a byte budget buys.
const PHOTO_LADDER = [24kb 48kb 96kb 160kb 240kb 420kb 800kb 1200kb]
const VIDEO_SIZE = 24mb
# The one-megabyte files the kill-and-resume leg sends. Big enough that
# the send is measurably long, small enough that many of them land.
const RESUME_SIZE = 1mb

# Generates the library the drill ingests, unless one is already there.
#
# Synthetic, and the lane says so out loud. What it carries honestly is
# not the pixels but the *shapes* an ingest has to survive: nested
# folders, a ladder of sizes from a note to a video, byte-identical
# duplicates so the have-protocol's dedupe is exercised, a `node_modules`
# for the skip ladder, two symlinks, and one file nobody can read.
#
# `--from` swaps the library half for a real one; the two small folders
# the watch and resume legs need are still generated beside it, because
# nothing may write into somebody's actual photos.
export def drill_corpus [
	dir: string # where the corpus lives — outside the lane home, `stack up` wipes that
	--gb: float = 0.3 # roughly this many GB of generated photos and videos
	--from: string = "" # a real library for the ingest leg
]: nothing -> record {
	let root = ($dir | path expand)
	let real = ($from | is-not-empty)
	let library = if $real { ($from | path expand) } else { $"($root)/library" }
	let plan = {
		mode: (if $real { "real" } else { "generated" })
		gb: $gb
		library: $library
	}
	let stamp = $"($root)/corpus.json"
	# A corpus is minutes of disk on the big sizes, and the drill is meant
	# to be run more than once. Same plan, same folder: keep it.
	if ($stamp | path exists) {
		let was = (try { open $stamp } catch { {} })
		if ($was | get -o mode) == $plan.mode and ($was | get -o gb) == $plan.gb and ($was | get -o library) == $plan.library {
			# Counted again rather than remembered: with `--from` the library
			# is somebody's real folder and may have grown since last time.
			let now = (drill_walk $plan.library)
			let kept = ($was | merge {files: ($now | length), bytes: ($now | get size | math sum | default 0)})
			print $"[drill] corpus: reusing ($root) — (drill_count $kept.files) files, (drill_bytes $kept.bytes)"
			return $kept
		}
	}
	rm -rf $root
	mkdir $root

	if not $real {
		if not ($library | path exists) { mkdir $library }
		make_library $library $gb
	}
	make_flat $"($root)/later" 120 96kb
	make_flat $"($root)/resume" (resume_files $gb) $RESUME_SIZE
	# The Takeout door gets a copy, never the checked-in fixture itself:
	# `dacru takeout` reads a folder Google gave you, and the drill must
	# not be the reason a fixture ever changes under a test.
	let takeout = $"($root)/takeout"
	^cp -r ($env.PWD | path join "dacru/tests/fixtures/takeout") $takeout

	let counted = (drill_walk $library)
	let out = ($plan | merge {
		root: $root
		later: $"($root)/later"
		resume: $"($root)/resume"
		takeout: $takeout
		files: ($counted | length)
		bytes: ($counted | get size | math sum)
	})
	$out | to json | save -f $stamp
	print $"[drill] corpus: ($out.mode) — (drill_count $out.files) files, (drill_bytes $out.bytes) at ($root)"
	$out
}

# How many one-megabyte files the resume leg sends. A floor, because the
# leg's whole point is to kill the send *while it is sending* and too
# small has no middle to catch — and a ceiling, because past a few hundred
# megabytes a longer send proves nothing the first one didn't.
def resume_files [gb: float]: nothing -> int {
	[([(($gb * 1000.0 * 0.25) | into int) 96] | math max) 400] | math min
}

# `n` flat files of one size — what the watch and resume legs want, where
# the shape under test is the pass, not the folder.
def make_flat [dir: string, n: int, size: filesize] {
	mkdir $dir
	for i in 0..<$n { write_photo $"($dir)/IMG_($i).jpg" $size }
}

# The library itself: photos by year and month, notes a few folders deep,
# a couple of videos, the duplicates, the skip ladder and the oddities.
def make_library [root: string, gb: float] {
	let total = (($gb * 1000.0 * 1000.0 * 1000.0) | into int)
	let videos_n = ([(($total * 0.15 / ($VIDEO_SIZE | into int)) | into int) 2] | math max)
	let photo_budget = ([($total - ($videos_n * ($VIDEO_SIZE | into int))) 1] | math max)
	let avg = ($PHOTO_LADDER | each {|s| $s | into int } | math avg)
	let photos_n = ([(($photo_budget / $avg) | into int) 200] | math max)
	let notes_n = ($photos_n * 2)

	# Photos, in the folders a phone's backup makes.
	let years = 2016..2025
	for y in $years { for m in 1..12 { mkdir $"($root)/photos/($y)/($m | fill -a r -c '0' -w 2)" } }
	let months = ($years | each {|y| 1..12 | each {|m| $"($root)/photos/($y)/($m | fill -a r -c '0' -w 2)" } } | flatten)
	let ladder_n = ($PHOTO_LADDER | length)
	let months_n = ($months | length)
	for i in 0..<$photos_n {
		let dir = ($months | get ($i mod $months_n))
		write_photo $"($dir)/IMG_($i | fill -a r -c '0' -w 5).jpg" ($PHOTO_LADDER | get ($i mod $ladder_n))
	}

	# Notes: the long tail. Thousands of small files is the half of an
	# ingest that costs walk time rather than wire time.
	for b in 0..<32 { mkdir $"($root)/notes/box_($b)" }
	for i in 0..<$notes_n {
		let text = (1..(8 + ($i mod 40)) | each {|l| $"line ($l) of note ($i)" } | str join "\n")
		$text | save -f $"($root)/notes/box_($i mod 32)/note_($i).md"
	}

	mkdir $"($root)/videos"
	for i in 0..<$videos_n { write_photo $"($root)/videos/VID_($i).mp4" $VIDEO_SIZE }

	# Byte-identical copies, so the have-protocol's `by_hash` has something
	# to dedupe and the drill can watch it carry one copy of two files.
	mkdir $"($root)/dupes"
	let some = (drill_walk $"($root)/photos" | get rel | first 24)
	for f in ($some | enumerate) { ^cp $"($root)/photos/($f.item)" $"($root)/dupes/copy_($f.index).jpg" }

	# The skip ladder: named-reproducible, receipted, never carried.
	for p in [left right] { mkdir $"($root)/code/node_modules/($p)" }
	for i in 0..<60 {
		$"module.exports = ($i);" | save -f $"($root)/code/node_modules/(if ($i mod 2) == 0 { 'left' } else { 'right' })/mod_($i).js"
	}
	"console.log('mine')" | save -f $"($root)/code/index.js"

	# The oddities, one of each: something that isn't bytes of yours, and
	# something we're not allowed to read.
	mkdir $"($root)/oddities"
	^ln -sfn $"($months | first)/IMG_00000.jpg" $"($root)/oddities/shortcut.jpg"
	^ln -sfn "nowhere.jpg" $"($root)/oddities/dangling.jpg"
	write_photo $"($root)/oddities/unreadable.jpg" 40kb
	^chmod 000 $"($root)/oddities/unreadable.jpg"
}

# ── the readers ─────────────────────────────────────────────────────────

# What is actually on disk under `root`: one row per file, symlink and
# special, relative path and size. `find` rather than `ls **/*` because a
# corpus is tens of thousands of entries and one of them is unreadable.
#
# A `find` that couldn't read something still hands back everything it
# could, and the complaint is printed rather than swallowed: an empty walk
# taken for "no files here" is how this whole drill would pass while
# asserting nothing.
export def drill_walk [root: string]: nothing -> table {
	let out = (^find ($root | path expand) -mindepth 1 -not -type d -printf '%y\t%s\t%P\n' | complete)
	if $out.exit_code != 0 {
		print $"[drill] couldn't read all of ($root): ($out.stderr | lines | first)"
	}
	$out.stdout | lines | where ($it | is-not-empty) | each {|l|
		let f = ($l | split row "\t")
		{kind: ($f | get 0), size: ($f | get 1 | into int), rel: ($f | get 2)}
	}
}

# Where dacru left this root's manifest and receipt.
#
# Found by reading the receipts' first line rather than by re-deriving
# `ingest::out_key` — that key is a blake3 of the path, and a lane that
# re-implements a hash to find a file is a lane that breaks when the key
# changes shape.
export def drill_out [data: string, root: string, --kind: string = "ingest"]: nothing -> any {
	let want = $"# dacru ($kind) — ($root | path expand)"
	let dir = $"($data | path expand)/($kind)"
	if not ($dir | path exists) { return null }
	for d in (ls $dir | where type == dir | get name) {
		let receipt = $"($d)/receipt.txt"
		if not ($receipt | path exists) { continue }
		if (open $receipt | lines | first) == $want {
			return {dir: $d, manifest: $"($d)/manifest.jsonl", receipt: $receipt}
		}
	}
	null
}

# The manifest, as rows: what dacru decided to carry.
export def drill_manifest [path: string]: nothing -> table {
	if not ($path | path exists) { return [] }
	open $path | lines | where ($it | is-not-empty) | each {|l| $l | from json }
}

# Everything the receipt accounts for, as paths relative to the root.
#
# The line kinds are `ingest::write_receipt`'s, and the path sits in a
# different column per kind — `skip` names a folder, `unreadable` names a
# file. Anything unknown is ignored on purpose: a new line kind must not
# make the drill claim a file went missing.
export def drill_receipted [path: string]: nothing -> record {
	if not ($path | path exists) { return {paths: [], dirs: [], refused: []} }
	let rows = (open $path | lines | where not ($it | str starts-with "#") | each {|l| $l | split row "\t" })
	# The path's column is the line kind's business, not a convention:
	# `skip` leads with the rule that caught the folder and `house` with
	# which wall it was, so both put the path second.
	let path_at = {skip: 2, house: 2, git: 1, symlink: 1, special: 1, unreadable: 1, dirty: 1, refused: 1}
	let col = {|kind| $path_at | get -o $kind }
	{
		paths: ($rows | where {|r| ($r | get 0) in [symlink special unreadable dirty] }
			| each {|r| $r | get -o 1 | default "" })
		# `skip`, `house` and `git` name a folder: everything under it is
		# written down by that one line.
		dirs: ($rows | where {|r| ($r | get 0) in [skip house git] }
			| each {|r| $r | get -o (do $col ($r | get 0)) | default "" }
			| where ($it | is-not-empty))
		refused: ($rows | where {|r| ($r | get 0) == "refused" } | each {|r| $r | get -o 1 | default "" })
	}
}

# `skip` lines name a folder — the receipt for `code/node_modules` is the
# receipt for every file under it.
export def drill_covered [rel: string, dirs: list<string>]: nothing -> bool {
	($dirs | any {|d| $rel == $d or ($rel | str starts-with $"($d)/") })
}

# ── the doors ───────────────────────────────────────────────────────────

# The have-protocol, asked by the lane itself: which of these does the
# node not hold? The same door dacru speaks, so "what the node actually
# holds" is the node's own answer and not a stat of its disk.
export def drill_missing [door: string, cookie: string, hashes: list<string>]: nothing -> list<string> {
	mut missing = []
	# kurji caps a batch at 10,000 hashes (`ingest::MAX_BATCH`); ask in
	# halves of that so a corpus twice the cap is still one loop.
	for group in ($hashes | chunks 5000) {
		let r = (fed_req $"($door)/kurji/ingest/have" --method POST --json {hashes: $group} --cookie $cookie --timeout 60sec)
		if not $r.up or $r.status != 200 {
			error make {msg: $"the have door answered ($r.status): ($r.body)"}
		}
		$missing = ($missing | append (($r.body | from json).missing))
	}
	$missing
}

# The safety screen, as the front door serves it. `null` when the box
# won't answer — a caller waiting for green has to tell "not yet" from
# "not there".
export def drill_safety [door: string, cookie: string]: nothing -> any {
	let r = (fed_req $"($door)/vreji/safety" --cookie $cookie --timeout 30sec)
	if not $r.up or $r.status != 200 { return null }
	try { $r.body | from json } catch { null }
}

# Is the screen as good as a box of one can be?
#
# Green, or amber for the one reason a single household is *always* amber
# for: `copies: 2` × `spread: households` has nowhere to put the second
# copy. The screen calls that row `spread` and means it as a state, not an
# error. Anything else lit — a stale seal, a scrub that hasn't run, a
# corrupt blob — is a failure, and so is red however it got there.
export def drill_screen_ok [s: record]: nothing -> bool {
	if ($s | get -o state) == "red" { return false }
	let lit = ($s | get -o checks | default [] | where {|c| $c.state != "green" } | get id)
	($lit | all {|id| $id == "spread" })
}

# The screen in one line, the way the front door would put it.
export def drill_screen_say [s: record]: nothing -> string {
	let lit = ($s | get -o checks | default [] | where {|c| $c.state != "green" } | get id)
	if ($lit | is-empty) { return $"green — ($s.headline)" }
	$"($s.state) on ($lit | str join ', ') — ($s.headline)"
}

# The blob store, weighed: what kurji actually holds on disk. The delta
# across a leg is how the drill says "nothing was duplicated" — a second
# copy of a blob would be a second file. `kurji/blobs` is
# `common::home::local("kurji")` (docs/data_dir.md), content-addressed two
# nibbles deep.
export def drill_store [home: string]: nothing -> record {
	let dir = $"($home | path expand)/kurji/blobs"
	if not ($dir | path exists) { return {files: 0, bytes: 0} }
	let rows = (drill_walk $dir)
	{files: ($rows | length), bytes: ($rows | get size | math sum | default 0)}
}

# Every blob the store holds, by name — the name *is* the blake3, so this
# is the node's own list of what it has, read off the fanout.
export def drill_blobs [home: string]: nothing -> list<string> {
	let dir = $"($home | path expand)/kurji/blobs"
	if not ($dir | path exists) { return [] }
	drill_walk $dir | get rel | each {|r| $r | path basename }
}

# The command as a person would have typed it, which means from here —
# an absolute path to a corpus five directories down is the transcript
# saying "a script wrote this".
export def drill_said [args: list<string>]: nothing -> string {
	$args | each {|a| $a | str replace $"($env.PWD)/" "" } | str join " "
}

# One dacru command, against the lane's box, with its own data dir — the
# same shape `dev dacru` gives a person, minus the cargo run.
#
# Prints the command first: the drill's claim is that this is a stream a
# person could have typed, and a transcript that shows the typing is how
# that claim is checked.
export def drill_dacru [
	bin: string
	data: string
	args: list<string>
	--stdin: string = "" # what to answer a prompt with (the login's password)
	--quiet # keep the output for the caller instead of showing it
]: nothing -> record {
	print $"  $ dacru (drill_said $args)"
	let call = {|| if ($stdin | is-empty) {
		^$bin --data $data ...$args | complete
	} else {
		$stdin | ^$bin --data $data ...$args | complete
	}}
	let r = (do $call)
	if not $quiet { print ($r.stdout | lines | each {|l| $"    ($l)" } | str join "\n") }
	if ($r.stderr | is-not-empty) { print ($r.stderr | lines | each {|l| $"    ($l)" } | str join "\n") }
	$r
}

# dacru in the background, its pid on file — the kill leg's half of
# `spawn_service`. Nothing else in the drill runs a command it doesn't
# wait for.
export def drill_spawn [bin: string, data: string, args: list<string>, logs: string, name: string] {
	print $"  $ dacru (drill_said $args)   &"
	let quoted = ($args | each {|a| $"'($a)'" } | str join " ")
	^sh -c $"nohup '($bin)' --data '($data)' ($quoted) > '($logs)/($name).log' 2>&1 & echo $! > '($logs)/($name).pid'"
}

# Set difference at library scale. A nested scan over tens of thousands of
# paths is minutes of nushell; two sorted files and `comm` is instant, and
# the drill has to stay honest at the size the owner will actually run.
export def drill_only_in [a: list<string>, b: list<string>]: nothing -> list<string> {
	if ($a | is-empty) { return [] }
	let dir = (^mktemp -d | str trim)
	($a | str join "\n") | save -f $"($dir)/a"
	($b | str join "\n") | save -f $"($dir)/b"
	let out = (^sh -c $"LC_ALL=C sort -u '($dir)/a' > '($dir)/as'; LC_ALL=C sort -u '($dir)/b' > '($dir)/bs'; comm -23 '($dir)/as' '($dir)/bs'" | complete)
	rm -rf $dir
	$out.stdout | lines | where ($it | is-not-empty)
}

# How many times the door was asked to land blobs. The access log is the
# one place that counts *requests* rather than what either end believes it
# sent — which is what "a re-run moves no bytes" has to be measured
# against, since a send with nothing missing skips the door entirely.
export def drill_posts [home: string, door: string]: nothing -> int {
	let log = $"($home | path expand)/logs/access.log"
	if not ($log | path exists) { return 0 }
	(open $log | lines | where ($it | str contains $"POST ($door) ") | length)
}

# The blob door's POSTs — the one door dacru's ingest pushes bytes through,
# named once here rather than spelled at each call site. A path that drifts
# out of step with dacru makes this count zero, and a zero would make
# "running it again moved nothing" pass for the wrong reason: the assertion
# below pairs it with the store's own byte delta so both have to agree.
export def drill_ingest_posts [home: string]: nothing -> int {
	drill_posts $home "/kurji/ingest/blobs"
}

# Waits until the door and its store are quiet: the access log stops growing
# and the store's own weight stops moving for a few reads in a row. A leg's
# command returning does not mean the box is done — a request the client gave
# up on keeps sealing server-side, and a retried batch can land after its
# predecessor's ack — so a window that starts reading the moment the previous
# command returns can charge the next leg for the last one's bytes.
# Bounded: a box that never settles is not a reason to hang the lane.
export def drill_settle [home: string, quiet: int = 8, cap: int = 60] {
	let log = $"($home | path expand)/logs/access.log"
	mut size = -1
	mut files = -1
	mut bytes = -1
	mut still = 0
	mut spent = 0
	while $still < $quiet and $spent < $cap {
		sleep 500ms
		$spent = $spent + 1
		let now_size = (if ($log | path exists) { (ls $log | get 0.size | into int) } else { 0 })
		let now = (drill_store $home)
		let now_files = ($now.files | into int)
		let now_bytes = ($now.bytes | into int)
		if ($now_size == $size) and ($now_files == $files) and ($now_bytes == $bytes) {
			$still = $still + 1
		} else {
			$still = 0
		}
		$size = $now_size
		$files = $now_files
		$bytes = $now_bytes
	}
}

# The 429s the door answered, whoever asked. The drill's honesty check on
# the rate limiter: a run that was quietly throttled is a run whose
# timings mean something else.
export def drill_throttled [home: string]: nothing -> int {
	let log = $"($home | path expand)/logs/access.log"
	if not ($log | path exists) { return 0 }
	(open $log | lines | where ($it | str contains " 429 ") | length)
}
