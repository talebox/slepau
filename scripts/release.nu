#!/bin/nu

# The release lane: build every artifact, sign the APK, move the channel head.
#
# Workstream E of `docs/talebox_family.md`, points 2, 3 and 5. The mechanism
# is a library — `pool::release`, driven by `pool release …` (and, once the
# one binary carries `pool::cli::Cmd`, by `talebox release …`, which is the
# same code and not a copy of it). What lives here is the part that is a
# toolchain tax: which arches get built, where their files land, and how the
# Android package gets signed before any of it is sealed into the pool.
#
# ── the two keys ────────────────────────────────────────────────────────────
#
#   keys/release.k     the release root's Ed25519 secret. **Publisher only.**
#                      Minted by the first `publish_release`, signs channel
#                      heads and nothing else, and does not belong on a
#                      family node. $K_RELEASE.
#   keys/release.pub   its public half — 32 bytes, what a node verifies a
#                      release with, and the only half that belongs on one.
#                      $K_RELEASE_PUB.
#
# Both are gitignored, and both are named in the escrow ceremony
# (docs/talebox_recovery.md) along with the Android keystore, because a
# recovery kit that rebuilds the estate but not the ability to ship the
# family a new binary is half a kit.
#
# ── the whole lane, in order ────────────────────────────────────────────────
#
#   init_apk_keystore                       # once, ever. See scripts/app.nu
#   publish_release --version 0.4.2 --apk   # build, sign, seal, sign the head
#   release_show                            # what the channel points at
#   deploy_release anty.dev                 # a sealed archive to the node
#
# A node then takes it by itself: `talebox release check`, `stage`, `promote`,
# re-exec, and a crash-loop inside the grace window rolls back to the kept
# binary without anybody being woken up. `docs/talebox_release.md` is the
# whole picture; this file is only what the maintainer's machine has to do.

use env.nu *
use build.nu build_web
use start.nu build_node
use app.nu [build_app, build_app_android, apk_path]

# The channels a family node follows. Any [a-z0-9_] name works; these two
# are the ones with a meaning attached.
const CHANNELS = [stable canary]

# Where `build_node` puts the one binary, per `scripts/start.nu`.
const NODE_OUT = "out/bin_node"

# This machine's Rust triple, the way rustc spells it — which is the way an
# `--artifact node:<target>:…` spec has to spell it too.
export def host_triple []: nothing -> string {
	^rustc -vV | lines | where {|l| $l | str starts-with "host: " } | first
	| str replace "host: " "" | str trim
}

# Where `build_node --target X` leaves its binary.
def node_binary [target: string]: nothing -> string {
	let dir = if $target == (host_triple) { $NODE_OUT } else { $"($NODE_OUT)_($target)" }
	$"($dir)/talebox"
}

# `pool release …`. The pool binary is a shim over the same `pool::cli::Cmd`
# the one binary mounts, so this is `talebox release …` in every way that
# matters, and it works before the one binary can build.
def pool_release [args: list<string>] {
	cargo run --quiet --release --bin pool -- release ...$args
}

# The desktop bundle `build_app` just wrote. An AppImage if there is one,
# because it is the one a family member can actually double-click.
def desktop_bundle []: nothing -> string {
	let found = (
		[
			(glob "app/src-tauri/target/release/bundle/appimage/*.AppImage")
			(glob "app/src-tauri/target/release/bundle/deb/*.deb")
			(glob "app/src-tauri/target/release/bundle/dmg/*.dmg")
			(glob "app/src-tauri/target/release/bundle/msi/*.msi")
		] | flatten
	)
	if ($found | is-empty) { "" } else { $found | first }
}

# **The command a maintainer runs.** Build the artifacts, then move the head.
#
#   publish_release --version 0.4.2
#   publish_release --version 0.4.2 --channel canary
#   publish_release --version 0.4.2 --targets "x86_64-unknown-linux-gnu,aarch64-unknown-linux-gnu"
#   publish_release --version 0.4.2 --apk --desktop --notes "invites, safety screen"
#   publish_release --version 0.4.2 --dry-run      # print the publish, build nothing
#
# One publish, one head, one release: every artifact goes in the same
# `pool release publish`, so a phone and a box are never looking at two
# different versions of the same channel.
#
# The node binaries need a cross toolchain per non-host target (see the "For
# arm" section of readme.md); `--apk` needs the Android SDK/NDK and the
# family's keystore; `--desktop` needs the webkit2gtk stack `cargo tauri`
# wants. Each of those refuses with a sentence when it isn't there, and
# nothing is published unless every artifact was actually built.
export def publish_release [
	--version: string = ""      # default: the workspace version
	--channel: string = "stable"
	--targets: string = ""      # comma-separated Rust triples; empty is this host
	--notes: string = ""
	--apk                       # build and sign the Android package too
	--desktop                   # bundle this desktop too
	--rollback                  # publish a version older than the channel's, on purpose
	--dry-run                   # print the publish and build nothing
] {
	load_env_prod
	if not ($channel in $CHANNELS) {
		print $"'($channel)' isn't one of ($CHANNELS | str join ', ') — publishing to it anyway."
	}
	let version = if $version != "" { $version } else { $env.APP_VERSION }
	let targets = if $targets == "" {
		[(host_triple)]
	} else {
		$targets | split row "," | each {|t| $t | str trim } | where {|t| $t != "" }
	}

	if $dry_run {
		let specs = (
			[
				($targets | each {|t| $"node:($t):(node_binary $t)" })
				(if $apk { ["apk:android:<the signed .apk>"] } else { [] })
				(if $desktop { [$"desktop:(host_triple):<the bundle>"] } else { [] })
			] | flatten
		)
		print $"pool release publish --channel ($channel) --version ($version) \\"
		for s in $specs { print $"  --artifact ($s) \\" }
		print $"  --notes \"($notes)\""
		return
	}

	# The one binary embeds the web dist at compile time, so this is not
	# optional and not a separate step a human can forget.
	build_web

	mut artifacts = []
	for t in $targets {
		print $"\n[release] node binary for ($t)."
		if $t == (host_triple) { build_node } else { build_node --target $t }
		let path = (node_binary $t)
		if not ($path | path exists) {
			error make {msg: $"build_node left no ($path) — nothing published."}
		}
		$artifacts = ($artifacts | append $"node:($t):($path)")
	}

	if $apk {
		print "\n[release] the family's own signed APK."
		build_app_android --signed
		let path = (apk_path)
		if $path == "" {
			error make {msg: "No signed .apk under app/src-tauri/gen/android/app/build/outputs/ — nothing published."}
		}
		$artifacts = ($artifacts | append $"apk:android:($path)")
	}

	if $desktop {
		print "\n[release] desktop bundle."
		build_app
		let path = (desktop_bundle)
		if $path == "" {
			error make {msg: "No bundle under app/src-tauri/target/release/bundle/ — nothing published."}
		}
		$artifacts = ($artifacts | append $"desktop:(host_triple):($path)")
	}

	mut args = [publish --channel $channel --version $version --notes $notes]
	for a in $artifacts { $args = ($args | append [--artifact $a]) }
	if $rollback { $args = ($args | append "--rollback") }

	print $"\n[release] sealing ($artifacts | length) artifact\(s\) and signing the '($channel)' head."
	pool_release $args
}

# What a channel points at, and what it pointed at before.
export def release_show [--channel: string = "stable"] {
	load_env_prod
	pool_release [show --channel $channel]
}

# Is this box behind its channel? Needs only keys/release.pub.
export def release_check [--channel: string = "stable", --into: string = "", --running: string = ""] {
	load_env_prod
	mut args = [check --channel $channel]
	if $into != "" { $args = ($args | append [--into $into]) }
	if $running != "" { $args = ($args | append [--running $running]) }
	pool_release $args
}

# Point the head back: a new sequence carrying the build before this one.
#
# Fleet-wide, and the same operation whether one node already rolled itself
# back or none has. Needs the release secret, so it runs on the publisher's
# machine like `publish_release` does.
export def release_rollback [--channel: string = "stable"] {
	load_env_prod
	pool_release [rollback --channel $channel]
}

# A sealed archive of one channel, verified, on its way to a node.
#
# There is no wire yet (that is chapter 3), so a release travels the way
# everything else in this repo does: `export` → `verify` → `import`. The
# archive is self-verifying with no keys, which is exactly what makes rsync
# an acceptable transport for it.
#
#   deploy_release                        # just build and verify the archive
#   deploy_release anty.dev               # …and send it
#   deploy_release anty.dev --into /srv/talebox
export def deploy_release [
	host: string = ""
	--channel: string = "stable"
	--into: string = "/srv/talebox"
] {
	load_env_prod
	let kit = $"out/release/($channel).tale"
	mkdir out/release

	print $"[release] exporting release_($channel) → ($kit)"
	cargo run --quiet --release --bin pool -- export --dataset $"release_($channel)" --out $kit
	cargo run --quiet --release --bin pool -- verify $kit

	if $host == "" {
		print $"\n($kit) is ready. `deploy_release <host>` sends it, or copy it by hand —"
		print "it verifies on the far end with no keys at all."
		return
	}

	print $"\n[release] ($kit) → root@($host):($into)/incoming/"
	# mkdir over ssh rather than rsync --mkpath: the flag is rsync 3.2.3+ and
	# the box on the shelf is older than that more often than not
	ssh $"root@($host)" $"mkdir -p ($into)/incoming ($into)/keys"
	rsync -av $"($kit)/" $"root@($host):($into)/incoming/($channel).tale/"
	# The public half, and never the secret one. A node that already has it
	# gets the same 32 bytes again.
	if ("keys/release.pub" | path exists) {
		rsync -av keys/release.pub $"root@($host):($into)/keys/"
	}
	print "\n[release] importing it there."
	ssh $"root@($host)" $"cd ($into) && ./talebox import incoming/($channel).tale"
	print $"\nDone. Every node on '($channel)' takes it at its next check;"
	print $"`talebox release check --channel ($channel)` on the box says so now."
}
