#!/bin/nu

# The release lane: build every artifact, sign the APK, move the channel head.
# Publishing needs the release root secret, keys/release.k; a node verifies a
# release with keys/release.pub alone. Both are gitignored, and both are named
# in the escrow ceremony (docs/talebox_recovery.md).
# The release protocol itself is docs/talebox_release.md.
#
#   app keystore                  # once, ever. See scripts/app.nu
#   release publish               # node, dacru, APK and desktop package
#   release show                  # what the channel points at
#   release deploy anty.dev                # a sealed archive to the node

use env.nu *
use build.nu *
use app.nu *

# The channels a family node follows. Any [a-z0-9_] name works.
const CHANNELS = [stable canary]

# This machine's Rust triple, the way rustc spells it.
export def host_triple []: nothing -> string {
	^rustc -vV | lines | where {|l| $l | str starts-with "host: " } | first
	| str replace "host: " "" | str trim
}

# `release publish` builds the host triple bare (`build node`, no --target),
# so the host maps to the suffix-less dir. The dirs themselves are build.nu's
# (docs/dedup_2026-08-30.md 1.6) — never re-derived here.
def out_target [target: string]: nothing -> string {
	if $target == (host_triple) { "" } else { $target }
}

# Where `build node --target X` leaves its binary.
def node_binary [target: string]: nothing -> string {
	$"(node_out_dir (out_target $target))/talebox"
}

# The file a `node:` row names: the bare build `build node` left, or the copy
# of it that carries this release's seed (`seeded_binary`, build.nu) when there
# is anything to carry. One answer, asked by the dry run, by the seed step and
# by the row itself — so a printed plan cannot name a file the publish does not
# write.
def node_artifact [target: string, carries: bool]: nothing -> string {
	let bare = (node_binary $target)
	if $carries { (seeded_binary $bare) } else { $bare }
}

# Where `build dacru --target X` leaves the filesystem door.
def dacru_binary [target: string]: nothing -> string {
	$"(dacru_out_dir (out_target $target))/dacru"
}

# The node's cargo features, one row per triple.
#
# `web-search` (tavla's 50-engine metasearch, `slepau/talebox/Cargo.toml`) is
# the one feature a cross row cannot carry today: it is what enables
# `searxng-rs`, and with it the second HTTP/TLS stack, whose `openssl-sys`
# wants an aarch64 OpenSSL to link against — and Arch's `aarch64-linux-gnu-*`
# family is binutils, gcc, gdb, glibc and the kernel headers, with no openssl
# among them (a source build of one is the road when a cross row must have it).
# The host row keeps the full set, and a publish that drops the feature says so
# on its own line rather than quietly shipping two different binaries under one
# version.
def node_features [target: string]: nothing -> string {
	if $target == (host_triple) { $NODE_FEATURES } else { "lanli,progra" }
}

# dacru is FUSE, and FUSE is Linux — it rides beside the node binary for
# every linux triple and quietly sits out any other target.
def dacru_targets [targets: list<string>]: nothing -> list<string> {
	$targets | where {|t| $t | str contains "linux" }
}

# Run `pool release …`, a shim over the same `pool::cli::Cmd` the one binary mounts.
def pool_release [args: list<string>] {
	cargo run --quiet --release --bin pool -- release ...$args
}

# Where the pacman package is wrapped and `repo-add` runs. Disposable:
# every publish rebuilds it from the binary and app/pkg/.
const ARCH_OUT = "out/release/arch"

# The pacman architecture, the way pacman spells it: the triple's first
# component (x86_64-unknown-linux-gnu → x86_64).
def pacman_arch []: nothing -> string { host_triple | split row "-" | first }

# Refuse, by naming the missing binary, for anything a requested artifact
# needs — before a build, so a box that can't make the package says so
# instead of building everything up to the point that needs it.
def need_tool [tools: list<string>] {
	for tool in $tools {
		if (which $tool | is-empty) {
			error make {msg: $"No `($tool)` on PATH — the desktop package is wrapped with pacman's own tools \(the Arch dev box has them\)."}
		}
	}
}

# Wrap the binary `app build` left into a real .pkg.tar.zst (makepkg over
# app/pkg/PKGBUILD — repackaging, not rebuilding), then `repo-add` the
# household repo beside it. Returns the three paths publish seals.
def arch_package [version: string]: nothing -> record {
	need_tool [makepkg repo-add]
	let binary = "app/target/release/talebox-app"
	if not ($binary | path exists) {
		error make {msg: $"`app build` left no ($binary) — nothing to package."}
	}
	rm -rf $ARCH_OUT
	mkdir $ARCH_OUT
	open --raw app/pkg/PKGBUILD | str replace --all "@VERSION@" $version | save $"($ARCH_OUT)/PKGBUILD"
	cp $binary $"($ARCH_OUT)/talebox-app"
	# The filesystem door rides in the same package (PKGBUILD installs it to
	# /usr/bin/dacru), so pacman keeps it current with the app. The wrap is
	# host-triple like the app binary; cargo makes this a no-op when the
	# publish loop already built it.
	build dacru
	cp (dacru_binary (host_triple)) $"($ARCH_OUT)/dacru"
	cp app/pkg/talebox.desktop $"($ARCH_OUT)/talebox.desktop"
	# The unit ships filled in — the package's dacru is /usr/bin/dacru.
	open --raw dacru/pkg/dacru.service | str replace --all "@DACRU@" "/usr/bin/dacru" | save -f $"($ARCH_OUT)/dacru.service"
	cp app/pkg/talebox-autostart.desktop $"($ARCH_OUT)/talebox-autostart.desktop"
	cp app/src-tauri/icons/icon.png $"($ARCH_OUT)/talebox-app.png"
	# --nodeps: the runtime deps are for the boxes that install it, not the
	# box that wraps it — nothing is compiled here.
	do { cd $ARCH_OUT; ^makepkg --force --nodeps }
	let pkgs = (glob $"($ARCH_OUT)/talebox-app-*.pkg.tar.zst")
	if ($pkgs | is-empty) {
		error make {msg: $"makepkg left no .pkg.tar.zst under ($ARCH_OUT) — nothing published."}
	}
	let pkg = ($pkgs | first)
	# `talebox.db` is the name pacman fetches; repo-add writes the archive
	# and symlinks the bare name to it. `--new` so a stale entry never wins.
	do { cd $ARCH_OUT; ^repo-add --new talebox.db.tar.gz ($pkg | path basename) }
	{
		pkg: $pkg
		db: $"($ARCH_OUT)/talebox.db"
		files: $"($ARCH_OUT)/talebox.files"
	}
}

# Build the artifacts, then move the channel head. Needs keys/release.k.
# The head's version is the root workspace's (`Cargo.toml`): the published
# number, the node binary, the web bundle and the package. The app's is its
# own separate workspace's (`app/Cargo.toml`) — `scripts/env.nu` reads the
# first, `scripts/app.nu` reads the second for the APK's versionCode, and the
# shell reports the second about itself. One release number in both;
# `agent guards` refuses a tree where they differ.
#
# Desktop and Android are the defaults — they are what a family installs, and
# a plain `release publish` that quietly skipped them shipped a release nobody
# could install. Each has an opt-out for a box that can't build it:
#
#   release publish --channel canary
#   release publish --targets "x86_64-unknown-linux-gnu,aarch64-unknown-linux-gnu"
#   release publish --notes "invites, safety screen"
#   release publish --no-apk      # no Android SDK/NDK or keystore on this box
#   release publish --no-desktop  # no `cargo tauri` stack or makepkg/repo-add
#   release publish --no-seed     # a bare node binary, carrying nothing
#   release publish --dry-run     # print the publish, build nothing
#
# **The node carries its release.** After the APK and the package are built,
# the non-node artifacts are sealed into a seed and written onto a *copy* of
# each node binary — `<bare>.seeded` beside the build (`seeded_binary`,
# scripts/build.nu) — so a box founded from that binary serves its apps from
# the first second: no publish, no deploy, no `release.pub`
# (docs/talebox_release.md, "The seed"). The head's `node:` row names that
# copy and never the bare file, so the build is an *input*: byte-identical
# from one publish to the next, and a second publish overwrites the copy from
# it instead of growing anything. `--no-seed` produces exactly the artifact
# this lane shipped before the seed existed — every node row is the bare
# build, and no copy is written at all.
#
# The defaults are safe because the failure comes before the build and names
# the missing thing: the APK needs the Android SDK/NDK and the family's
# keystore (keys/apk-release.jks + .pass); the desktop package needs the
# webkit2gtk stack `cargo tauri` wants plus makepkg/repo-add, and the household
# repo (/release/arch/, docs/talebox_release.md) rides beside it. A box that
# can build one and not the other types exactly one opt-out. An opt-out is
# never silent: `pool release publish` prints a `carries no …` line per dropped
# kind.
#
# Every artifact goes in one `pool release publish`, and nothing is published
# unless every artifact was actually built. Non-host targets need a cross
# toolchain (readme.md, "For arm").
#
# **The path arguments are the lane's own scratch**, never typed here: the
# `--artifact kind:target:path` rows this script hands `pool release publish`
# are built into `out/` a few lines above and are a *read* location — the head
# carries `{kind, target, name, address}`, and the pool's file for those bytes
# is named by its hash. `--dry-run` prints them so a person can see what will
# be sealed.
#
# **Which box the channel lands in** is the one thing a publish has to decide:
# a channel is a dataset (`release_<channel>`) in *a box's* pool, and the pool
# CLI is the box it runs as — `TALEBOX_DATA`, else the `node/` folder beside
# the binary. On a published box that default is the box's own home and nobody
# names it; in a checkout `cargo run --release --bin pool` lives in
# `target/release`, so the default would sign the channel into the build
# directory (one `cargo clean` from gone) and mint that box's keys there. So:
# `--home`, else `TALEBOX_DATA`, else **this checkout's own box** — the dev
# lane's home, read from `config/dev.toml` so the two cannot drift. The chain
# is `channel_home`'s, shared with the reading verbs, so a publish and a
# `release show` cannot disagree about which box they mean — and neither
# founds one. Whichever it is, the line is printed before anything is built,
# and the choice has to reach the child processes (`TALEBOX_DATA` is what
# `pool/src/home.rs::home` reads).
export def "release publish" [
	--channel: string = "stable"
	--targets: string = ""      # comma-separated Rust triples; empty is this host
	--notes: string = ""
	--home: string = ""         # the box whose pool the channel is signed into; it must exist (channel_home)
	--no-apk                    # skip the signed Android package (built by default)
	--no-desktop                # skip the desktop pacman package (built by default)
	--no-seed                   # do not append the release's apps to the node binary
	--rollback                  # publish a version older than the channel's, on purpose
	--dry-run                   # print the publish and build nothing
] {
	load_env_prod
	let apk = (not $no_apk)
	let desktop = (not $no_desktop)
	let seeded = (not $no_seed)
	if not ($channel in $CHANNELS) {
		print $"'($channel)' isn't one of ($CHANNELS | str join ', ') — publishing to it anyway."
	}
	let version = $env.APP_VERSION
	let targets = if $targets == "" {
		[(host_triple)]
	} else {
		$targets | split row "," | each {|t| $t | str trim } | where {|t| $t != "" }
	}

	# **Where the channel lands** — `channel_home`, the one chain (this verb
	# had its own copy of it, so the writer and the readers could drift). The
	# printed line is publish's own: it names the dataset no reader needs.
	let home = (channel_home $home)
	$env.TALEBOX_DATA = $home
	print $"[release] the channel lands in ($home)/pool — dataset release_($channel)."

	# What rides beside the nodes: the filesystem door, the APK, the desktop
	# package and its repo metadata. Planned here, before anything is built,
	# because *is there anything to carry at all* decides whether the seed is
	# on — and therefore whether each `node:` row names the bare build or the
	# copy of it that carries them.
	let carrying = (
		[
			(dacru_targets $targets | each {|t| $"dacru:($t)" })
			(if $apk { ["apk:android"] } else { [] })
			(if $desktop {
				[$"desktop:(host_triple)" $"arch:(pacman_arch)" $"arch:(pacman_arch)"]
			} else { [] })
		] | flatten
	)
	let carries = ($seeded and ($carrying | is-not-empty))

	if $dry_run {
		let specs = (
			[
				($targets | each {|t| $"node:($t):(node_artifact $t $carries)" })
				(dacru_targets $targets | each {|t| $"dacru:($t):(dacru_binary $t)" })
				(if $apk { ["apk:android:<the signed .apk>"] } else { [] })
				(if $desktop {
					[
						$"desktop:(host_triple):<the .pkg.tar.zst>"
						$"arch:(pacman_arch):($ARCH_OUT)/talebox.db"
						$"arch:(pacman_arch):($ARCH_OUT)/talebox.files"
					]
				} else { [] })
			] | flatten
		)
		# The rows in the order the publish above hands them over, flag for
		# flag: a plan that prints something the real path does not do is the
		# bug this lane keeps having.
		print $"pool release publish --channel ($channel) --version ($version) \\"
		print $"  --notes \"($notes)\" \\"
		for s in $specs { print $"  --artifact ($s) \\" }
		if $rollback { print "  --rollback" }
		for t in $targets {
			print $"  (node_features $t) — ($t)'s node features"
		}
		if $no_apk { print "  (--no-apk: the release carries no apk row.)" }
		if $no_desktop { print "  (--no-desktop: the release carries no desktop or arch row.)" }
		if $no_seed {
			print "  (--no-seed: no seed at all — every node row is the bare build.)"
		} else if $carries {
			print "  (then: the seed is written onto a copy of each build — `talebox.seeded` beside it — and each node row names that copy, never the bare file.)"
		} else {
			print "  (then: nothing but nodes to carry — no seed, so every node row is the bare build.)"
		}
		return
	}

	# The same refusal publish gives, moved before the build it would waste.
	if not $rollback {
		pool_release [gate --channel $channel --version $version]
	}

	# Desktop is on unless opted out: name a missing pacman tool now, before
	# web+node+dacru are built and thrown away.
	if $desktop { need_tool [makepkg repo-add] }

	# The one binary embeds the web dist at compile time.
	build web

	mut nodes = []
	for t in $targets {
		let feats = (node_features $t)
		print $"\n[release] node binary for ($t)."
		if $feats != $NODE_FEATURES {
			print $"[release] ($t) carries no `web-search`: no cross OpenSSL to link it against \(see `node_features`\)."
		}
		build node --target (out_target $t) --features $feats
		let path = (node_binary $t)
		if not ($path | path exists) {
			error make {msg: $"`build node` left no ($path) — nothing published."}
		}
		$nodes = ($nodes | append {target: $t, bare: $path})
	}

	mut carried = []
	for t in (dacru_targets $targets) {
		print $"\n[release] the filesystem door for ($t)."
		if $t == (host_triple) { build dacru } else { build dacru --target $t }
		let path = (dacru_binary $t)
		if not ($path | path exists) {
			error make {msg: $"`build dacru` left no ($path) — nothing published."}
		}
		$carried = ($carried | append $"dacru:($t):($path)")
	}

	if $apk {
		print "\n[release] the family's own signed APK."
		app android --signed
		let path = (apk_path)
		if $path == "" {
			error make {msg: "No signed .apk under app/src-tauri/gen/android/app/build/outputs/ — nothing published."}
		}
		$carried = ($carried | append $"apk:android:($path)")
	}

	if $desktop {
		print "\n[release] the desktop app, wrapped as a pacman package."
		app build
		let repo = (arch_package $version)
		# The package is the desktop bundle for this triple (run.html and the
		# home island's update strip pick it by exact triple); the repo-add
		# metadata rides as `arch`, and the node serves all of it by filename
		# under /release/arch/ (slepau/talebox/src/release.rs).
		$carried = ($carried | append [
			$"desktop:(host_triple):($repo.pkg)"
			$"arch:(pacman_arch):($repo.db)"
			$"arch:(pacman_arch):($repo.files)"
		])
	}

	# The node carries its release. The seed is the release with its node rows
	# removed — root-signed, every non-node artifact inside — so a box founded
	# from this binary serves the apps from the first second, with nothing
	# published and nothing deployed (docs/talebox_release.md, "The seed").
	#
	# **It lands on a copy, never on the build.** `build node`'s file is an
	# input: a fresh copy of it is made beside it (`<bare>.seeded`) and the seed
	# is appended *there*, so the build is byte-identical from one publish to the
	# next, this publish's `node:` row names the copy, and one left over from an
	# earlier publish — or by hand — is overwritten from this build before
	# anything is sealed: a stale copy cannot be published silently. The step
	# runs after the APK and the package exist and before the publish seals the
	# binary, so the head names the copy that carries them.
	if $seeded and not $carries {
		print "[release] Nothing but nodes to publish — no seed to append."
	}
	if $carries {
		for n in $nodes {
			let seeded_path = (seeded_binary $n.bare)
			cp $n.bare $seeded_path
			mut seed_args = [
				seed
				--channel $channel
				--version $version
				--append-to $seeded_path
			]
			if $notes != "" { $seed_args = ($seed_args | append [--notes $notes]) }
			for spec in $carried { $seed_args = ($seed_args | append [--artifact $spec]) }
			print $"\n[release] ($seeded_path) carries ($carried | length) artifact\(s) in its seed; ($n.bare) is the bare build."
			pool_release $seed_args
		}
	}

	# The rows the publish signs, in the order the dry run above prints them:
	# the nodes first — each naming the copy that carries the release when there
	# is one, the bare build when there is not — then everything they carry.
	mut artifacts = []
	for n in $nodes {
		$artifacts = ($artifacts | append $"node:($n.target):(node_artifact $n.target $carries)")
	}
	$artifacts = ($artifacts | append $carried)

	mut args = [publish --channel $channel --version $version --notes $notes]
	for a in $artifacts { $args = ($args | append [--artifact $a]) }
	if $rollback { $args = ($args | append "--rollback") }

	print $"\n[release] sealing ($artifacts | length) artifact\(s\) and signing the '($channel)' head."
	pool_release $args
}

# **The box whose pool holds the channel** — one chain, and the two refusals
# that keep a verb from *inventing* the box it could not find: `--home`, else
# `TALEBOX_DATA`, else this checkout's own box (the dev lane's home,
# `config/dev.toml`).
#
# `release publish` had this chain and the readers did not, so `release show`
# opened the *release build's* default home instead (`pool/src/home.rs::home`:
# with no `TALEBOX_DATA` a box's home is `node/` beside the binary) — an empty
# pool at `target/release/node`, where opening a box **mints its keys**, and
# then answered 'never published' about a channel sitting in `.tmp/dev`.
#
# A home under `target/` is the build directory — `cargo clean` deletes it and
# the box keys are minted there fresh — and a home that isn't there is refused
# rather than founded, because opening a box **mints its keys**: a verb that
# cannot find a box says so, and a publish lands a channel *in* a box instead
# of making one on the way. The refusals live here, once, so no verb can be
# the one that still founds a box.
#
# `--home` is deliberately on the reading verbs too: a keeper with two boxes
# asks one of them what it holds.
def channel_home [home: string]: nothing -> string {
	let dir = if $home != "" {
		$home
	} else {
		$env | get -o TALEBOX_DATA | default (open config/dev.toml | get TALEBOX_DATA)
	}
	let dir = ($dir | path expand)
	if $dir == $"($env.PWD)/target" or ($dir | str starts-with $"($env.PWD)/target/") {
		error make {msg: $"($dir) is under the build directory — `cargo clean` deletes a channel signed there, and the box keys are minted there fresh. Name the box that should hold it: `--home <dir>`."}
	}
	if not ($dir | path exists) {
		error make {msg: $"No box at ($dir) — a box's pool is where a channel lives, and opening one mints its keys. Run the node there first, or name the box that has it: `--home <dir>`."}
	}
	$dir
}

# What a channel points at, and what it pointed at before.
export def "release show" [--channel: string = "stable", --home: string = ""] {  # --home: the box whose pool holds the channel (see channel_home)
	load_env_prod
	$env.TALEBOX_DATA = (channel_home $home)
	pool_release [show --channel $channel]
}

# Is this box behind its channel? Needs only keys/release.pub.
export def "release check" [--channel: string = "stable", --into: string = "", --running: string = "", --home: string = ""] {  # --home: see channel_home
	load_env_prod
	$env.TALEBOX_DATA = (channel_home $home)
	mut args = [check --channel $channel]
	if $into != "" { $args = ($args | append [--into $into]) }
	if $running != "" { $args = ($args | append [--running $running]) }
	pool_release $args
}

# Point the head back: a new sequence carrying the build before this one.
# Fleet-wide, and needs the release secret like `release publish` does.
export def "release rollback" [--channel: string = "stable", --home: string = ""] {  # --home: see channel_home
	load_env_prod
	$env.TALEBOX_DATA = (channel_home $home)
	pool_release [rollback --channel $channel]
}

# One command on the far end, and a *refusal here* when it failed there.
#
# A bare external in a nu script leaves its exit code in `$env.LAST_EXIT_CODE`
# and carries on, so this verb used to print `Done.` after a failed rsync or a
# refused import. `complete` is what makes the code readable; the far end's own
# words go into the refusal, because they are the only thing that says why.
def remote [dest: string, script: string]: nothing -> string {
	let run = (^ssh $dest $script out+err>| complete)
	if $run.exit_code != 0 {
		error make {msg: $"($dest) failed that \(ssh exit ($run.exit_code)\): ($run.stdout? | default "" | str trim)\n($run.stderr? | default "" | str trim)"}
	}
	$run.stdout
}

# The same, for pieces of the archive on their way over.
def send [src: string, dest: string] {
	let run = (^rsync -av $src $dest out+err>| complete)
	if $run.exit_code != 0 {
		error make {msg: $"rsync ($src) → ($dest) failed \(($run.exit_code)\): ($run.stderr? | default "" | str trim)"}
	}
	if ($run.stdout? | default "" | str trim) != "" { print ($run.stdout | str trim) }
}

# Export a sealed archive of one channel, verify it, and send it to a node.
# The archive is self-verifying with no keys, so any transport will do.
#
#   release deploy                        # just build and verify the archive
#   release deploy anty.dev               # …and send it, as root
#   release deploy rubend@rubendpc --into '~/tale'   # …or as any user
#
# `--into` is the folder the far end's **binary** is in, not a folder the
# archive is unpacked into: `./talebox` is run from there, its home is the
# `node/` beside it (`pool/src/home.rs::home`, a release build), and it reads
# `keys/release.pub` from there because `K_RELEASE_PUB`'s default is the
# relative `keys/release.pub` (`pool/src/lib.rs::K_RELEASE_PUB`) and that
# folder is the working directory. `/srv/talebox` is a system install
# (`slepau/talebox/pkg/boot-contract.conf`); `~/tale` is a user-service one.
export def "release deploy" [
	host: string = ""
	--channel: string = "stable"
	--into: string = "/srv/talebox"
	--home: string = ""   # the box whose pool holds the channel (see channel_home)
] {
	load_env_prod
	$env.TALEBOX_DATA = (channel_home $home)
	let kit = $"out/release/($channel).tale"
	mkdir out/release

	print $"[release] exporting release_($channel) → ($kit)"
	cargo run --quiet --release --bin pool -- export --dataset $"release_($channel)" --out $kit
	cargo run --quiet --release --bin pool -- verify $kit
	# What the archive names, before it travels: a deploy of the wrong version is
	# otherwise invisible until the far end's node restarts into it.
	print "[release] it holds:"
	pool_release [show --channel $channel]

	if $host == "" {
		print $"\n($kit) is ready. `release deploy <host>` sends it, or copy it by hand —"
		print "it verifies on the far end with no keys at all."
		return
	}

	# A bare host deploys as root; user@host deploys as that user.
	let dest = if ($host | str contains "@") { $host } else { $"root@($host)" }
	# The public half, and never the secret one — at the path this lane's own
	# verbs read it from, so the two cannot disagree about the family's key.
	let pub_key = ($env | get -o K_RELEASE_PUB | default "keys/release.pub")

	print $"\n[release] ($kit) → ($dest):($into)"
	# **Ask the far end before sending anything.** One round trip answers the
	# things this verb used to assume, and every one of them was a silent
	# failure: whether `./talebox` is there to import with, whether the box has
	# a `release.pub` (the import refuses a head it cannot verify, and exits 0
	# doing it), and which channel the box follows — `updates.channel`, `off` by
	# default (`slepau/talebox/src/update.rs::channel`), so a deploy onto a box
	# with it off lands a head nothing will ever act on. Through `sh -c` with the
	# path single-quoted: the far end's login shell may not be POSIX, and the
	# inner `sh` is what expands `~` in ($into).
	let probe = $"cd ($into) 2>/dev/null || { echo into-missing; exit 0; }\necho into-ok\n[ -x ./talebox ] && echo binary-ok || echo binary-missing\n[ -f ./keys/release.pub ] && echo release-pub-here || echo release-pub-missing\n./talebox settings updates.channel 2>/dev/null | head -1 | while read -r said; do echo channel:$said; done"
	let facts = (remote $dest $"sh -c '($probe)'")
	print "\n[release] the far end says:"
	for line in ($facts | lines | where {|l| $l | is-not-empty }) { print $"  ($line)" }

	if ($facts | str contains "into-missing") {
		error make {msg: $"($dest) has no ($into) — a deploy lands in the folder the far end's binary is in. Name it with `--into`: `~/tale` for a user-service box, /srv/talebox for a system one."}
	}
	if ($facts | str contains "binary-missing") {
		error make {msg: $"($dest):($into) has no ./talebox, so nothing there can import a release. Put the node binary there first, or `--into` the folder it is in."}
	}
	let sending_pub = ($pub_key | path exists)
	if ($facts | str contains "release-pub-missing") and (not $sending_pub) {
		error make {msg: $"($dest):($into)/keys/release.pub is missing, and there is no ($pub_key) here to send. A box judges a release head by its own release.pub \(pool/src/release.rs::root_public\): without one the import lands the blobs and refuses the head."}
	}
	# Which channel that box follows, and therefore whether any of this matters.
	let said = ($facts | lines | where {|l| $l | str starts-with "channel:" } | first | default "")
	let followed = ($said | str replace "channel:" "" | str trim | split words | first | default "")
	if $followed == "off" {
		print $"\n[release] ⚠ ($dest) follows no channel: `updates.channel` is off, which is its default. The head will land in its pool and nothing there will take it — turn it on with `talebox settings updates.channel ($channel)` on that box \(or TALEBOX_UPDATE=($channel) in its unit\) and restart it."
	} else if $followed != "" and $followed != $channel {
		print $"\n[release] ⚠ ($dest) follows '($followed)', and this archive is '($channel)': the head lands in its pool and that node will not look at it."
	}

	# mkdir over ssh rather than rsync --mkpath: that flag is rsync 3.2.3+
	remote $dest $"sh -c 'mkdir -p ($into)/incoming ($into)/keys'"
	send $"($kit)/" $"($dest):($into)/incoming/($channel).tale/"
	if $sending_pub {
		send $pub_key $"($dest):($into)/keys/"
	} else {
		print $"[release] ($pub_key) is not here; ($dest) verifies with its own."
	}

	print "\n[release] importing it there."
	let report = (remote $dest $"sh -c 'cd ($into) && ./talebox import incoming/($channel).tale'")
	print ($report | str trim)
	# **Did the head land?** `import` exits 0 with a head it refused, so the
	# report's own numbers are the only answer — and `Done.` over a refused head
	# is the failure this verb was twice caught in. A `-1` is a report this
	# script cannot read, which is not a yes.
	let heads = ($report | parse --regex 'heads\s+(?<accepted>\d+) accepted, (?<present>\d+) already held, (?<refused>\d+) refused' | first | default {accepted: -1, present: -1, refused: -1})
	let accepted = ($heads.accepted | into int)
	let present = ($heads.present | into int)
	let refused = ($heads.refused | into int)
	if $accepted < 0 {
		error make {msg: $"($dest) didn't say what it took from the archive — an older build? Its own words are above."}
	}
	if $refused > 0 {
		error make {msg: $"($dest) refused the '($channel)' head, and said why above \(usually a missing or different keys/release.pub, or a newer head already there\) — nothing here nudged it."}
	}
	if $accepted == 0 and $present == 0 {
		error make {msg: $"($dest) took no head from the archive: it carries no release_($channel) head at all. `release show` here says what it does hold."}
	}

	# What the box itself says it holds now, and the nudge that makes it act: a
	# HUP ends the poll loop's sleep, so the box takes the release now instead of
	# at its next tick (`slepau/talebox/src/update.rs::spawn_gated`). Only a
	# running node hears it — and only a box that follows this channel does
	# anything with what it hears.
	let after = (remote $dest $"sh -c 'cd ($into) && ./talebox release show --channel ($channel); pkill -HUP -x talebox && echo NUDGED || echo NOT-RUNNING'")
	print $"\n[release] what ($dest) holds now:"
	for line in ($after | lines | where {|l| ($l | is-not-empty) and $l != "NUDGED" and $l != "NOT-RUNNING" }) { print $"  ($line)" }
	let nudged = (($after | str trim) | str ends-with "NUDGED")
	if $followed != $channel {
		let follows = if $followed == "" { "didn't say which channel it follows" } else { $"follows '($followed)'" }
		print $"\nThe head is in ($dest)'s pool, and that box ($follows) — so whether it takes this one is its own answer: `talebox release check --channel ($channel)` there says where it stands."
	} else if $nudged {
		print $"\nDone. ($dest) is taking it now; every other node on '($channel)' at its next check."
	} else {
		print $"\nThe head is in ($dest)'s pool, and no talebox process there answered the signal: it looks at the channel when it next starts."
	}
}
