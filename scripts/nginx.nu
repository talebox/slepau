#!/bin/nu

# The one renderer: `config/routes.toml` + `config/nginx/parts/` -> a complete,
# disposable nginx prefix directory.
#
# Nothing here ever edits a tracked file. Every config nginx reads is written
# fresh into `.tmp/nginx/<flavor>/` (dev, stack) or `out/nginx*` (server,
# device), which is why the tracked tree stays clean on every machine — the
# thing `config/nginx/nginx.sh` used to get wrong by sed'ing the repo in place.
#
#   render_nginx dev                     # -> .tmp/nginx/dev, unprivileged :8000
#   render_nginx server --out out/nginx  # TLS + subdomains + the lasna relay
#   render_nginx device --out out/nginx  # an armv7 box: front door only
#   render_nginx stack --out .tmp/e2e    # a throwaway stack, ports +120
#   check_nginx_all                      # `nginx -t` on all four
#
# Four flavors, one function per shape. The subdomain layout
# (`chunk.talebox.dev/app`) and the path layout (`talebox.local/chunk/app`)
# come from the *same* per-service record, so they cannot drift: a location
# block for chunk is emitted once, prefixed or not.
#
# Only `sites/` is rewritten on a re-render; `logs/` survives, because a
# running nginx's pid file lives there and that is how `run_dev` reloads.
#
# See docs/routing_plan.md for why this exists.

# ── the table ───────────────────────────────────────────────────────────────

# The routing table itself. Every script that needs a port asks here.
export def load_routes []: nothing -> record {
	open config/routes.toml
}

# A lane's port offset (`dev` = 0, `docker` = +500, `stack` = +120).
export def lane_offset [lane: string = "dev"]: nothing -> int {
	let lanes = (load_routes).lanes
	if $lane in $lanes { ($lanes | get $lane).offset } else { 0 }
}

# Every port for a lane: `{auth: 4121, chunk: 4122, …, web: 4120, nginx: 8123}`.
# Replaces `STACK_PORTS`, `docker.nu`'s `ports` record and the `400X -> 450X`
# sed, all of which used to know the map independently.
export def route_ports [lane: string = "dev"]: nothing -> record {
	let r = load_routes
	let lanes = $r.lanes
	let off = (lane_offset $lane)
	let nginx = if $lane in $lanes { ($lanes | get $lane | get -o nginx | default 80) } else { 80 }
	$r.slepau
	| transpose name svc
	| reduce -f {web: ($r.web.port + $off), nginx: $nginx} {|it, acc|
		$acc | insert $it.name ($it.svc.port + $off)
	}
}

# ── little helpers ──────────────────────────────────────────────────────────

def indent []: string -> string {
	$in | lines | each {|l| if ($l | str trim | is-empty) { "" } else { $"\t($l)" } } | str join "\n"
}

def join_blocks [blocks: list<string>]: nothing -> string {
	$blocks | where {|b| not ($b | str trim | is-empty) } | str join "\n\n"
}

# A page matcher written for the subdomain shape (`= /`, `~ ^/app`), moved
# into the path shape (`= /chunk/`, `~ ^/chunk/app`).
def page_matcher [matcher: string, prefix: string]: nothing -> string {
	if ($matcher | str starts-with "= ") {
		let p = ($matcher | str substring 2..)
		if $prefix == "" { $"= ($p)" } else if $p == "/" { $"= ($prefix)/" } else { $"= ($prefix)($p)" }
	} else if ($matcher | str starts-with "~ ^") {
		let p = ($matcher | str substring 3..)
		$"~ ^($prefix)($p)"
	} else {
		error make {msg: $"routes.toml: don't know how to prefix the location matcher '($matcher)'"}
	}
}

# One html page off the web dist. `brotli_static` picks the .br twin Parcel
# writes; the plain file is always beside it, so a box without the module
# still serves.
def page_block [matcher: string, file: string, web: string]: nothing -> string {
	$"location ($matcher) {
	brotli_static on;
	rewrite ^ /($file) break;
	root ($web);
}"
}

# ── the pieces every host is made of ────────────────────────────────────────

# The service's api, at `prefix`.
def api_location [svc: record, prefix: string, ctx: record]: nothing -> string {
	# A trailing slash on both sides is what strips the prefix, so
	# `/chunk/foo` and `chunk.host/foo` reach the same route.
	let body = if ($svc | get -o max_body) != null {
		"include sites/media.part;\n\tinclude sites/slepau.part;"
	} else {
		"include sites/slepau.part;"
	}
	$"location ($prefix)/ {
	proxy_pass http://127.0.0.1:($svc.port + $ctx.offset)/;
	($body)
}"
}

# Everything one slepau needs on a host, at `prefix`: "" for the subdomain
# shape, "/<name>" for the path shape. This function is the reason the two
# shapes cannot disagree.
def svc_locations [name: string, svc: record, prefix: string, ctx: record]: nothing -> string {
	let up = $"http://127.0.0.1:($svc.port + $ctx.offset)"
	mut blocks = []

	# `/` bounces to the app, for the slepau with no landing page
	let redirect = ($svc | get -o root_redirect)
	if $redirect != null {
		$blocks = ($blocks | append $"rewrite ^($prefix)/?$ ($prefix)($redirect) redirect;")
	}

	# the html pages, straight off the dist
	for page in ($svc | get -o pages | default {} | transpose matcher file) {
		$blocks = ($blocks | append (page_block (page_matcher $page.matcher $prefix) $page.file $ctx.web))
	}

	$blocks = ($blocks | append (api_location $svc $prefix $ctx))

	# the websocket. One idiom — an exact match — replacing the three the
	# hand-written configs had grown, including `~ stream$`, which matched
	# any uri *ending* in "stream".
	#
	# Both spellings on a subdomain host: the apps hardcode `/chunk/stream`
	# and `/media/stream` (web/apps/*/store.js) even when they're served
	# from chunk.<domain>, while samn's asks for `/stream`.
	if ($svc | get -o stream | default false) {
		let paths = if $prefix == "" { ["", $"/($name)"] } else { [$prefix] }
		for p in $paths {
			$blocks = ($blocks | append $"location = ($p)/stream {
	rewrite ^ /stream break;
	proxy_pass ($up);
	include sites/stream.part;
}")
		}
	}

	join_blocks $blocks
}

# The auth api, on every host: one login session for the whole box.
def auth_location [ctx: record]: nothing -> string {
	$"# The auth api, on every host \(one session for the box\)
location /auth/ {
	proxy_pass http://127.0.0.1:($ctx.ports.auth)/;
	include sites/slepau.part;
}"
}

# Every hashed asset Parcel built, shared by every app.
def web_location [ctx: record]: nothing -> string {
	$"# Static assets \(js/css/fonts\), shared by every app
location /web/ {
	brotli_static on;
	alias ($ctx.web)/;
	expires $expires;
}"
}

# /login: POST is auth's api, GET is the login page.
def login_location [ctx: record]: nothing -> string {
	$"# /login: POST is auth's api, GET is the page
location /login {
	include sites/slepau.part;
	brotli_static on;

	if \($request_method = POST \) {
		proxy_pass http://127.0.0.1:($ctx.ports.auth);
	}
	if \($request_method = GET \) {
		rewrite ^ /login/index.html break;
		root ($ctx.web);
	}
}"
}

# Media's routes on a host that isn't media's own: photos embedded in a note
# come from here. Plus the internal sendfile() targets, inert unless the
# service sets MEDIA_XACCEL.
def media_locations [ctx: record]: nothing -> string {
	let media = $ctx.routes.slepau.media
	let up = $"http://127.0.0.1:($media.port + $ctx.offset)"
	$"# Media, for the photos embedded in a page
location /media/ {
	proxy_pass ($up)/;
	include sites/media.part;
	include sites/slepau.part;
}
location = /media/stream {
	rewrite ^ /stream break;
	proxy_pass ($up);
	include sites/stream.part;
}
# Internal-only sendfile\(\) targets, inert unless media sets MEDIA_XACCEL
include sites/media.internal;"
}

# TLS + per-host access log, the two things `build.nu`'s sed used to add.
def host_head [name: string, ctx: record]: nothing -> string {
	mut lines = []
	if $ctx.access_log {
		$lines = ($lines | append $"access_log logs/($name)-access.log compression;")
	}
	if $ctx.ssl {
		$lines = ($lines | append $"ssl_certificate ($ctx.cert_dir)/fullchain.pem; # managed by Certbot")
		$lines = ($lines | append $"ssl_certificate_key ($ctx.cert_dir)/privkey.pem; # managed by Certbot")
	}
	$lines | str join "\n"
}

def listen_lines [ctx: record, default_server: bool]: nothing -> string {
	let suffix = ([(if $ctx.ssl { " ssl" } else { "" }), (if $default_server { " default_server" } else { "" })] | str join "")
	mut lines = [$"listen ($ctx.listen)($suffix);"]
	if $ctx.ipv6 {
		# `chunk.localhost` resolves to ::1 as well as 127.0.0.1, so both
		# families have to listen or half the clients stall before falling back.
		$lines = ($lines | append $"listen [::]:($ctx.listen)($suffix);")
	}
	$lines | str join "\n"
}

def server_block [name: string, server_name: string, default_server: bool, body: string, ctx: record]: nothing -> string {
	let head = (join_blocks [(listen_lines $ctx $default_server) $"server_name ($server_name);" (host_head $name $ctx)])
	$"server {
(join_blocks [$head $body] | indent)
}
"
}

# ── the hosts ───────────────────────────────────────────────────────────────

# One slepau on its own subdomain: `chunk.talebox.dev`, `chunk.localhost`.
def subdomain_host [name: string, svc: record, ctx: record]: nothing -> string {
	mut blocks = [(svc_locations $name $svc "" $ctx)]
	# Its own path shape too: an app served from chunk.<domain> still asks
	# for `/chunk/…` in places (its socket does), and a path-shaped url
	# pasted from the front door has to keep working here.
	$blocks = ($blocks | append (api_location $svc $"/($name)" $ctx))
	if $name != "auth" { $blocks = ($blocks | append (auth_location $ctx)) }
	$blocks = ($blocks | append (web_location $ctx))
	$blocks = ($blocks | append (login_location $ctx))
	if ($svc | get -o media | default false) {
		$blocks = ($blocks | append (media_locations $ctx))
	}
	server_block $name $"~^($name)" false (join_blocks $blocks) $ctx
}

# The front door: the box as one host, every slepau by path. This is the
# only shape the app, the guest door and a device ever see.
def front_host [ctx: record]: nothing -> string {
	let front = $ctx.routes.front
	mut blocks = [$"index home.html index.html;\nroot ($ctx.web)/($front.root);"]

	for page in ($front | get -o pages | default {} | transpose matcher file) {
		$blocks = ($blocks | append (page_block $page.matcher $page.file $ctx.web))
	}

	mut has_media = false
	for name in ($front | get -o slepau | default []) {
		let svc = ($ctx.routes.slepau | get $name)
		$blocks = ($blocks | append $"# ── ($name) ──\n(svc_locations $name $svc $"/($name)" $ctx)")
		if $name == "media" { $has_media = true }
	}
	if $has_media {
		$blocks = ($blocks | append $"# Internal-only sendfile\(\) targets, inert unless media sets MEDIA_XACCEL\ninclude sites/media.internal;")
	}

	for pub in ($front | get -o public | default {} | transpose path service) {
		let svc = ($ctx.routes.slepau | get $pub.service)
		# No trailing slash on proxy_pass: the service owns this path itself
		$blocks = ($blocks | append $"# The guest face, served by ($pub.service) with nothing stripped
location ($pub.path) {
	proxy_pass http://127.0.0.1:($svc.port + $ctx.offset);
	include sites/slepau.part;
}")
	}

	$blocks = ($blocks | append (web_location $ctx))
	$blocks = ($blocks | append (login_location $ctx))
	server_block "front" $ctx.front_name true (join_blocks $blocks) $ctx
}

# lasna's relay: every `<proquint>.talebox` that isn't a plajva name is a
# device on the other end of the tunnel, reached through the client leg.
#
# The stream location stays a *regex* here, on purpose: what travels this
# server is another box's whole path shape, so `/chunk/stream` and
# `/media/stream` have to upgrade too.
def relay_host [ctx: record]: nothing -> string {
	let lasna = $ctx.routes.slepau.lasna
	let up = $"http://127.0.0.1:($lasna.relay.client)"
	let body = $"location / {
	proxy_pass ($up);
	include sites/slepau.part;
}
location ~ /stream$ {
	proxy_pass ($up);
	include sites/stream.part;
}"
	let name = '"~((?!lasna)[aioubdfghjklmnprstvz]{5})\.talebox"'
	server_block "lasna_relay" $name false $body $ctx
}

# ── nginx.conf itself ───────────────────────────────────────────────────────

def render_nginx_conf [ctx: record]: nothing -> string {
	mut conf = (open config/nginx/nginx.conf)
	if not $ctx.brotli {
		$conf = ($conf | str replace --all --regex '(?m)^load_module.*$' "# brotli_static module not installed; serving uncompressed assets")
	}
	if $ctx.unprivileged {
		# nginx's default temp paths live under /var/lib/nginx and are
		# http-context, so they can't ride along on `-g`.
		$conf = ($conf | str replace "http {" "http {
  client_body_temp_path logs/body;
  proxy_temp_path logs/proxy;
  fastcgi_temp_path logs/fastcgi;
  uwsgi_temp_path logs/uwsgi;
  scgi_temp_path logs/scgi;")
	}
	$conf
}

# ── the renderer ────────────────────────────────────────────────────────────

# Renders a whole nginx prefix directory for one flavor.
#
#   flavor  dev     the dev loop: front door + every subdomain, unprivileged
#           server  the deployment: TLS, per-host logs, docker ports, relay
#           device  an armv7 box: front door only, device wildcard name
#           stack   a throwaway test/app stack: front door only, temp paths
#
# Returns the directory it wrote, so callers can `nginx -p (render_nginx …)`.
export def render_nginx [
	flavor: string
	--out: string # where to write it (default: .tmp/nginx/<flavor>)
	--listen: int # override the flavor's listen port
	--offset: int # override the lane's port offset
	--web: string # the web dist root nginx serves files from
	--media-dir: string # X-Accel originals (sites/media.internal)
	--media-cache-dir: string # X-Accel artifacts
	--quiet
]: nothing -> string {
	let routes = load_routes
	let root = $env.PWD

	let base = match $flavor {
		"dev" => {
			listen: $routes.lanes.dev.nginx, lane: "dev", ipv6: true, ssl: false,
			subdomains: true, relay: false, access_log: false, unprivileged: true,
			web: $"($root)/web/dist", front_name: "~^talebox",
			out: ".tmp/nginx/dev",
		}
		"server" => {
			listen: 443, lane: "docker", ipv6: false, ssl: true,
			subdomains: true, relay: true, access_log: true, unprivileged: false,
			web: "/srv/http/tale_web", front_name: "~^talebox",
			out: "out/nginx",
		}
		"device" => {
			listen: 80, lane: "docker", ipv6: false, ssl: false,
			subdomains: false, relay: false, access_log: false, unprivileged: false,
			web: "/srv/http/tale_web",
			front_name: '"~^((?!lasna)[aioubdfghjklmnprstvz]{5}\.)?talebox"',
			out: "out/nginx_device",
		}
		"stack" => {
			listen: $routes.lanes.stack.nginx, lane: "stack", ipv6: true, ssl: false,
			subdomains: false, relay: false, access_log: false, unprivileged: true,
			web: $"($root)/web/dist", front_name: "~^talebox",
			out: ".tmp/nginx/stack",
		}
		_ => { error make {msg: $"unknown nginx flavor '($flavor)'; try dev, server, device or stack"} }
	}

	let dir = ($out | default $base.out)
	let offset = ($offset | default (lane_offset $base.lane))
	let web_root = ($web | default $base.web)

	# The X-Accel aliases. Absolute, because nginx resolves an alias against
	# its prefix and not against the service's working directory.
	let media_conf = if $flavor == "dev" { (open config/media/dev.toml) } else { {} }
	let m_dir = ($media_dir | default (
		if $flavor == "dev" { $"($root)/($media_conf.MEDIA_FOLDER)" } else { "/srv/media" }
	))
	let m_cache = ($media_cache_dir | default (
		if $flavor == "dev" { $"($root)/($media_conf.CACHE_FOLDER)" } else { "/srv/media_cache" }
	))

	# The brotli module is loaded by absolute path on nginx.conf's first
	# line. A box without it degrades instead of refusing to start: Parcel
	# writes an uncompressed twin beside every .br.
	let brotli_module = "/usr/lib/nginx/modules/ngx_http_brotli_static_module.so"
	let brotli = if $flavor in ["server" "device"] { true } else { ($brotli_module | path exists) }

	let ctx = {
		routes: $routes
		offset: $offset
		web: $web_root
		listen: ($listen | default $base.listen)
		ipv6: $base.ipv6
		ssl: $base.ssl
		access_log: $base.access_log
		unprivileged: $base.unprivileged
		front_name: $base.front_name
		cert_dir: $routes.tls.cert_dir
		brotli: $brotli
		ports: (route_ports $base.lane)
	}

	# `sites/` is rewritten from scratch — a stale rendered file is a bug
	# nobody would find — but `logs/` survives: a running nginx's pid file
	# lives there, and re-rendering under it is how `run_dev` reloads.
	rm -rf $"($dir)/sites"
	mkdir $"($dir)/sites" $"($dir)/logs"

	render_nginx_conf $ctx | save --force $"($dir)/nginx.conf"
	cp config/nginx/mime.types $"($dir)/mime.types"
	# The parts are the good kind of dedup: copied beside the output so
	# `include sites/slepau.part` keeps resolving under the prefix.
	cp config/nginx/parts/slepau.part $"($dir)/sites/slepau.part"
	cp config/nginx/parts/stream.part $"($dir)/sites/stream.part"

	let banner = $"# Rendered by scripts/nginx.nu from config/routes.toml \(flavor: ($flavor)\).\n# Do not edit — edit the table.\n"

	$"($banner)client_max_body_size ($routes.slepau.media.max_body);\n"
	| save --force $"($dir)/sites/media.part"

	$"($banner)# X-Accel-Redirect targets for the media service \(docs/media-planner.md\).
#
# `internal` means neither is reachable from outside; only an upstream
# redirect can enter them. Two of them, because originals and artifacts are
# two folders — and putting them on two volumes \(HDD originals, SSD cache\)
# is the supported storage tiering, so one alias could never cover both.
#
# Only used when the service sets MEDIA_XACCEL to /_media/. Serving these
# paths without that \(or that without these\) is a 404, which is exactly why
# it is opt-in on both sides.
location /_media/original/ {
	internal;
	alias ($m_dir)/;
}
location /_media/cache/ {
	internal;
	alias ($m_cache)/;
}
" | save --force $"($dir)/sites/media.internal"

	# 0_ keeps the front door first, the way 0_lasna_server.conf used to:
	# nginx includes sites/*.conf in glob order, and the first matching
	# server_name regex wins.
	$"($banner)\n(front_host $ctx)" | save --force $"($dir)/sites/0_front.conf"

	if $base.subdomains {
		for it in ($routes.slepau | transpose name svc) {
			$"($banner)\n(subdomain_host $it.name $it.svc $ctx)"
			| save --force $"($dir)/sites/($it.name).conf"
		}
	}
	if $base.relay {
		$"($banner)\n(relay_host $ctx)" | save --force $"($dir)/sites/0_lasna_relay.conf"
	}

	if not $quiet {
		let n = (ls $"($dir)/sites" | length)
		print $"[nginx] rendered ($flavor) -> ($dir) \(($n) files, upstreams at +($offset)\)"
	}
	$dir
}

# `nginx -t` on a rendered flavor. The renderer's first acceptance gate.
export def check_nginx [flavor: string = "dev"] {
	let dir = (render_nginx $flavor --quiet)
	# The shipped nginx.conf names no `pid`, and the compiled default
	# (/run/nginx.pid) needs root even for a syntax check.
	^nginx -p $"($env.PWD)/($dir)" -c nginx.conf -g "pid logs/nginx.pid;" -t
	print $"[nginx] ($flavor) config is valid"
}

# Every flavor, rendered and checked. Cheap enough to run before a commit.
export def check_nginx_all [] {
	for flavor in [dev server device stack] {
		# `nginx -t` really binds the sockets and really opens the
		# certificates, so the two deployed flavors are checked for *shape*:
		# same render, on an unprivileged port, without certbot's files.
		let dir = (render_nginx $flavor --out $".tmp/nginx/check_($flavor)" --listen 8999 --quiet)
		if $flavor == "server" {
			glob $"($dir)/sites/*.conf" | each {|f|
				open --raw $f
				| str replace --all --regex '(?m)^\s*ssl_certificate.*$' ""
				| str replace --all --regex '(?m)^(\s*listen [^;\n]*) ssl' '${1}'
				| save --force $f
			}
		}
		^nginx -p $"($env.PWD)/($dir)" -c nginx.conf -g "pid logs/nginx.pid;" -t
		print $"[nginx] ($flavor) ok"
	}
	rm -rf .tmp/nginx/check_dev .tmp/nginx/check_server .tmp/nginx/check_device .tmp/nginx/check_stack
}
