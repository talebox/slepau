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
# The version is the workspace version — every artifact (binary, web bundle,
# APK versionCode) is built from Cargo.toml, so bumping it there is the one
# and only place a release gets its number.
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
# the non-node artifacts are sealed into a seed and appended to each node
# binary, so a box founded from that binary serves its apps from the first
# second — no publish, no deploy, no `release.pub` (docs/talebox_release.md,
# "The seed"). The head then names the seeded binary. `--no-seed` produces
# exactly the artifact this lane shipped before the seed existed.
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
# lane's home, read from `config/dev.toml` so the two cannot drift. Whichever
# it is, the line is printed before anything is built, and the choice has to
# reach the child processes (`TALEBOX_DATA` is what `pool/src/home.rs::home`
# reads).
export def "release publish" [
	--channel: string = "stable"
	--targets: string = ""      # comma-separated Rust triples; empty is this host
	--notes: string = ""
	--home: string = ""         # the box whose pool the channel is signed into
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

	# **Where the channel lands** — see the header: `--home`, else
	# `TALEBOX_DATA`, else this checkout's own box (the dev lane's home).
	let home = if $home != "" {
		$home
	} else {
		$env | get -o TALEBOX_DATA | default (open config/dev.toml | get TALEBOX_DATA)
	}
	$env.TALEBOX_DATA = ($home | path expand)
	print $"[release] the channel lands in ($env.TALEBOX_DATA | path expand)/pool — dataset release_($channel)."

	if $dry_run {
		let specs = (
			[
				($targets | each {|t| $"node:($t):(node_binary $t)" })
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
		print $"pool release publish --channel ($channel) --version ($version) \\"
		for s in $specs { print $"  --artifact ($s) \\" }
		print $"  --notes \"($notes)\""
		for t in $targets {
			print $"  (node_features $t) — ($t)'s node features"
		}
		if $seeded {
			print "  (then: the non-node artifacts are appended to each node binary as its seed.)"
		}
		return
	}

	# A home under the repo's `target/` is the build directory: a channel
	# signed there does not survive a clean, and the box keys it seals with
	# are minted there fresh — so this is refused *before* `gate` opens that
	# pool, not after it has made one.
	if ($env.TALEBOX_DATA | str starts-with $"($env.PWD)/target/") {
		error make {msg: $"The channel would be signed into ($env.TALEBOX_DATA) — the build directory, which `cargo clean` deletes, and where the box keys would be minted fresh. Name the box that should hold it: `release publish --home <dir>`."}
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

	mut artifacts = []
	for t in $targets {
		let feats = (node_features $t)
		print $"\n[release] node binary for ($t)."
		if $feats != $NODE_FEATURES {
			print $"[release] ($t) carries no `web-search`: no cross OpenSSL to link it against (see `node_features`)."
		}
		build node --target (out_target $t) --features $feats
		let path = (node_binary $t)
		if not ($path | path exists) {
			error make {msg: $"`build node` left no ($path) — nothing published."}
		}
		$artifacts = ($artifacts | append $"node:($t):($path)")
	}

	for t in (dacru_targets $targets) {
		print $"\n[release] the filesystem door for ($t)."
		if $t == (host_triple) { build dacru } else { build dacru --target $t }
		let path = (dacru_binary $t)
		if not ($path | path exists) {
			error make {msg: $"`build dacru` left no ($path) — nothing published."}
		}
		$artifacts = ($artifacts | append $"dacru:($t):($path)")
	}

	if $apk {
		print "\n[release] the family's own signed APK."
		app android --signed
		let path = (apk_path)
		if $path == "" {
			error make {msg: "No signed .apk under app/src-tauri/gen/android/app/build/outputs/ — nothing published."}
		}
		$artifacts = ($artifacts | append $"apk:android:($path)")
	}

	if $desktop {
		print "\n[release] the desktop app, wrapped as a pacman package."
		app build
		let repo = (arch_package $version)
		# The package is the desktop bundle for this triple (run.html and the
		# home island's update strip pick it by exact triple); the repo-add
		# metadata rides as `arch`, and the node serves all of it by filename
		# under /release/arch/ (slepau/talebox/src/release.rs).
		$artifacts = ($artifacts | append [
			$"desktop:(host_triple):($repo.pkg)"
			$"arch:(pacman_arch):($repo.db)"
			$"arch:(pacman_arch):($repo.files)"
		])
	}

	# The node carries its release. The seed is the release with its node rows
	# removed — root-signed, every non-node artifact appended — so a box
	# founded from this binary serves the apps from the first second, with
	# nothing published and nothing deployed (docs/talebox_release.md, "The
	# seed"). It is appended here, after the APK and the package exist and
	# before the publish seals the binary, so the head names the seeded build.
	if $seeded {
		let carried = ($artifacts | where {|a| not ($a | str starts-with "node:") })
		if ($carried | is-empty) {
			print "[release] Nothing but nodes to publish — no seed to append."
		} else {
			for t in $targets {
				let binary = (node_binary $t)
				mut seed_args = [
					seed
					--channel $channel
					--version $version
					--append-to $binary
				]
				if $notes != "" { $seed_args = ($seed_args | append [--notes $notes]) }
				for spec in $carried { $seed_args = ($seed_args | append [--artifact $spec]) }
				print $"\n[release] ($binary) carries ($carried | length) artifact\(s) in its seed."
				pool_release $seed_args
			}
		}
	}

	mut args = [publish --channel $channel --version $version --notes $notes]
	for a in $artifacts { $args = ($args | append [--artifact $a]) }
	if $rollback { $args = ($args | append "--rollback") }

	print $"\n[release] sealing ($artifacts | length) artifact\(s\) and signing the '($channel)' head."
	pool_release $args
}

# **The box whose pool holds the channel** — one chain, for every verb that
# has to find it: `--home`, else `TALEBOX_DATA`, else this checkout's own box
# (the dev lane's home, `config/dev.toml`).
#
# `release publish` had this chain and the readers did not, so `release show`
# opened the *release build's* default home instead (`pool/src/home.rs::home`:
# with no `TALEBOX_DATA` a box's home is `node/` beside the binary) — an empty
# pool at `target/release/node`, where opening a box **mints its keys**, and
# then answered 'never published' about a channel sitting in `.tmp/dev`. A home
# under `target/` is exactly what `release publish` refuses by name; a verb that
# cannot find a box says so rather than making one.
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
	if not ($dir | path exists) {
		error make {msg: $"No box at ($dir). Name the one whose pool holds the channel: `--home <dir>`."}
	}
	$dir
}

# What a channel points at, and what it pointed at before.
export def "release show" [--channel: string = "stable", --home: string = ""] {
	load_env_prod
	$env.TALEBOX_DATA = (channel_home $home)
	pool_release [show --channel $channel]
}

# Is this box behind its channel? Needs only keys/release.pub.
export def "release check" [--channel: string = "stable", --into: string = "", --running: string = "", --home: string = ""] {
	load_env_prod
	$env.TALEBOX_DATA = (channel_home $home)
	mut args = [check --channel $channel]
	if $into != "" { $args = ($args | append [--into $into]) }
	if $running != "" { $args = ($args | append [--running $running]) }
	pool_release $args
}

# Point the head back: a new sequence carrying the build before this one.
# Fleet-wide, and needs the release secret like `release publish` does.
export def "release rollback" [--channel: string = "stable", --home: string = ""] {
	load_env_prod
	$env.TALEBOX_DATA = (channel_home $home)
	pool_release [rollback --channel $channel]
}

# Export a sealed archive of one channel, verify it, and send it to a node.
# The archive is self-verifying with no keys, so any transport will do.
#
#   release deploy                        # just build and verify the archive
#   release deploy anty.dev               # …and send it, as root
#   release deploy rubend@rubendpc --into '~/tale'   # …or as any user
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

	if $host == "" {
		print $"\n($kit) is ready. `release deploy <host>` sends it, or copy it by hand —"
		print "it verifies on the far end with no keys at all."
		return
	}

	# A bare host deploys as root; user@host deploys as that user.
	let dest = if ($host | str contains "@") { $host } else { $"root@($host)" }
	print $"\n[release] ($kit) → ($dest):($into)/incoming/"
	# mkdir over ssh rather than rsync --mkpath: that flag is rsync 3.2.3+
	# Through `sh -c`: the remote login shell may not be POSIX (nushell boxes).
	ssh $dest $"sh -c 'mkdir -p ($into)/incoming ($into)/keys'"
	rsync -av $"($kit)/" $"($dest):($into)/incoming/($channel).tale/"
	# The public half, and never the secret one.
	if ("keys/release.pub" | path exists) {
		rsync -av keys/release.pub $"($dest):($into)/keys/"
	}
	print "\n[release] importing it there."
	ssh $dest $"sh -c 'cd ($into) && ./talebox import incoming/($channel).tale'"
	# The node polls its channel on a timer; a HUP ends the current sleep,
	# so the box takes the release now instead of at its next tick.
	ssh $dest "sh -c 'pkill -HUP -x talebox || true'"
	print $"\nDone. This box is taking it now; every other node on '($channel)'"
	print $"at its next check. `talebox release check --channel ($channel)` says so."
}
