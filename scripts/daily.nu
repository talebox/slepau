#!/bin/nu

# The daily drivers: one word each for the things a day actually needs.
# Thin shims over the families — `commands dev` / `commands release` have
# the full controls.

use dev.nu *
use release.nu *

# The whole dev box: `up`, `up auth chunk`, `up --node`. Same knobs as `dev up`.
export def up [
	...services: string # which slepau to start (default: dev.nu's usual set)
	--node # one `talebox` process instead of per-service ones
	--release
	--no-web # don't start `yarn watch`
	--port: int # nginx port (default: routes.toml's lanes.dev.nginx)
] {
	if $port == null {
		dev up ...$services --node=$node --release=$release --no-web=$no_web
	} else {
		dev up ...$services --node=$node --release=$release --no-web=$no_web --port=$port
	}
}

# Tears down exactly what `up` started (--all: every lane).
export def down [--all, --force] {
	dev down --all=$all --force=$force
}

# What's up, from the pid files (--all: every lane).
export def status [--all]: nothing -> table {
	dev status --all=$all
}

# The filesystem door, against the dev lane: `dacru login <user>`,
# `dacru mount .tmp/dacru_mount`, `dacru -- watch ~/notes --every 30`
# (a bare `--` before any dacru flag).
export def dacru [...args: string] {
	dev dacru ...$args
}

# Build everything and push it out: `release publish` with the works — web,
# node, dacru, the signed APK and the desktop package — then the sealed
# archive to the box.
#
#   deploy                              # -> rubend@rubendpc:~/tale
#   deploy anty.dev --into /srv/talebox # any other box works too
#   deploy --no-apk --no-desktop        # just the node + dacru binaries
export def deploy [
	host: string = "rubend@rubendpc"
	--into: string = "~/tale"
	--channel: string = "stable"
	--notes: string = ""
	--no-apk # skip the signed Android package
	--no-desktop # skip the desktop pacman package
] {
	release publish --channel $channel --notes $notes --apk=(not $no_apk) --desktop=(not $no_desktop)
	release deploy $host --channel $channel --into $into
}
