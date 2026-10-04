#!/bin/nu

# The one renderer: `config/routes.toml` + `config/nginx/parts/` -> a complete,
# disposable nginx prefix directory. No nginx config is hand-edited or
# rewritten in place; the table is the routing truth and this renders it.
#
#   nginx render dev                     # -> .tmp/dev/nginx, unprivileged :8000
#   nginx render server --out out/nginx  # TLS + subdomains + the lasna relay
#   nginx render fed_north               # one of the two-node lane's doors
#   nginx check [flavor]                 # `nginx -t`, one flavor or all six

# The routing table itself. Every script that needs a port asks here.
export def load_routes []: nothing -> record {
	open config/routes.toml
}

# A lane's port offset (`dev` = 0, `docker` = +500, `stack` = +120).
#
# `--shift` (or `TALEBOX_LANE_SHIFT`, set by a lane lease — scripts/lease.nu)
# moves the whole lane family at once, so two suites can run side by side on
# one machine. Zero everywhere a human types a command.
export def lane_offset [lane: string = "dev", --shift: int]: nothing -> int {
	let lanes = (load_routes).lanes
	let base = if $lane in $lanes { ($lanes | get $lane).offset } else { 0 }
	$base + ($shift | default (lane_shift))
}

# The run's shift: `TALEBOX_LANE_SHIFT` as a number, 0 when unset.
export def lane_shift []: nothing -> int {
	$env | get -o TALEBOX_LANE_SHIFT | default "0" | into int
}

# Every port for a lane: `{auth: 4121, chunk: 4122, …, web: 4120, nginx: 8123}`,
# shifted when `--shift` (or the lease's env var) says so.
export def route_ports [lane: string = "dev", --shift: int]: nothing -> record {
	let r = load_routes
	let lanes = $r.lanes
	let shift = ($shift | default (lane_shift))
	let off = (lane_offset $lane --shift $shift)
	let nginx = if $lane in $lanes {
		(($lanes | get $lane | get -o nginx | default 80) + $shift)
	} else { 80 }
	$r.slepau
	| transpose name svc
	| reduce -f {web: ($r.web.port + $off), nginx: $nginx} {|it, acc|
		$acc | insert $it.name ($it.svc.port + $off)
	}
}

# The proquint alphabet, off the one regex that already crosses languages
# (config/regex.toml's PROQUINT) — never a second copy of the letters
# (docs/dedup_2026-08-30.md 2.12).
def proquint_class []: nothing -> string {
	let abc = ((open config/regex.toml).PROQUINT | parse -r '\[(?<a>[a-z]+)\]' | get 0.a)
	$"[($abc)]"
}

def indent []: string -> string {
	$in | lines | each {|l| if ($l | str trim | is-empty) { "" } else { $"\t($l)" } } | str join "\n"
}

def join_blocks [blocks: list<string>]: nothing -> string {
	$blocks | where {|b| not ($b | str trim | is-empty) } | str join "\n\n"
}

# Moves a subdomain-shaped matcher (`= /`, `~ ^/app`) into the path shape.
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

# One html page off the web dist; `brotli_static` picks the .br twin Parcel writes.
def page_block [matcher: string, file: string, web: string]: nothing -> string {
	$"location ($matcher) {
	brotli_static on;
	rewrite ^ /($file) break;
	root ($web);
}"
}

# One `/stream` proxy block — the four websocket doors emit it from here
# rather than four literals (docs/dedup_2026-08-30.md 2.10). `--rewrite`
# moves a prefixed path back to the bare uri the service mounts.
def stream_location [matcher: string, up: string, --rewrite: string = ""]: nothing -> string {
	let rw = if ($rewrite | is-empty) { "" } else { $"rewrite ^ ($rewrite) break;\n\t" }
	$"location ($matcher) {
	($rw)proxy_pass ($up);
	include sites/stream.part;
}"
}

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

# Everything one slepau needs on a host, at `prefix`: "" subdomain, "/<name>" path.
def svc_locations [name: string, svc: record, prefix: string, ctx: record]: nothing -> string {
	let up = $"http://127.0.0.1:($svc.port + $ctx.offset)"
	mut blocks = []

	let redirect = ($svc | get -o root_redirect)
	if $redirect != null {
		$blocks = ($blocks | append $"rewrite ^($prefix)/?$ ($prefix)($redirect) redirect;")
	}

	# `app = true`: the member UI is a shell island, so the old member-door
	# urls bounce to the one member url, `/app/<name>…`. On a subdomain the
	# shell lives on the *front* host, so the bounce crosses hosts; `$http_host`
	# keeps the port, which `server_name` would drop.
	if ($svc | get -o app | default false) {
		if $prefix == "" {
			$blocks = ($blocks | append $"location ~ ^/app\(?<rest>$|/.*$\) {
	if \($http_host ~ ^($name)\\.\(?<front>.+\)$\) {
		return 302 $scheme://$front/app/($name)$rest;
	}
	return 302 /app/($name)$rest;
}")
		} else {
			$blocks = ($blocks | append $"location ~ ^($prefix)/app\(?<rest>$|/.*$\) {
	return 302 /app/($name)$rest;
}")
		}
	}

	for page in ($svc | get -o pages | default {} | transpose matcher file) {
		$blocks = ($blocks | append (page_block (page_matcher $page.matcher $prefix) $page.file $ctx.web))
	}

	$blocks = ($blocks | append (api_location $svc $prefix $ctx))

	# An *exact* match, so it can't swallow any uri merely ending in "stream".
	# Both spellings on a subdomain host: apps hardcode `/chunk/stream` even
	# when served from chunk.<domain>, while samn's asks for `/stream`.
	if ($svc | get -o stream | default false) {
		let paths = if $prefix == "" { ["", $"/($name)"] } else { [$prefix] }
		for p in $paths {
			$blocks = ($blocks | append (stream_location $"= ($p)/stream" $up --rewrite "/stream"))
		}
	}

	join_blocks $blocks
}

def auth_location [ctx: record]: nothing -> string {
	$"# The auth api, on every host \(one session for the box\)
location /auth/ {
	proxy_pass http://127.0.0.1:($ctx.ports.auth)/;
	include sites/slepau.part;
}"
}

def web_location [ctx: record]: nothing -> string {
	$"# Static assets \(js/css/fonts\), shared by every app
location /web/ {
	brotli_static on;
	alias ($ctx.web)/;
	expires $expires;
	# Public, hashed bytes, the same for everyone. Said out loud because
	# chunk's pages run in a sandbox — an opaque origin, `ends::PAGE_CSP` —
	# and fetch their module script and fonts cross-origin from here.
	add_header Access-Control-Allow-Origin *;
}"
}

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

# The one include both kurji-routing hosts emit; the file itself is rendered
# once per prefix (docs/dedup_2026-08-30.md 2.11).
def media_internal_include []: nothing -> string {
	$"# Internal-only sendfile\(\) targets, inert unless kurji sets MEDIA_XACCEL\ninclude sites/media.internal;"
}

# kurji's routes on a host that isn't kurji's own — the same api + stream
# blocks kurji's own door gets (docs/dedup_2026-08-30.md 2.11), so a
# header or timeout fix lands on every host that embeds photos.
def kurji_locations [ctx: record]: nothing -> string {
	let kurji = $ctx.routes.slepau.kurji
	let up = $"http://127.0.0.1:($kurji.port + $ctx.offset)"
	join_blocks [
		$"# kurji, for the photos embedded in a page\n(api_location $kurji '/kurji' $ctx)"
		(stream_location "= /kurji/stream" $up --rewrite "/stream")
		(media_internal_include)
	]
}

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

# One slepau on its own subdomain: `chunk.talebox.dev`, `chunk.localhost`.
def subdomain_host [name: string, svc: record, ctx: record]: nothing -> string {
	mut blocks = [(svc_locations $name $svc "" $ctx)]
	# Its own path shape too, so urls pasted from the front door keep working.
	$blocks = ($blocks | append (api_location $svc $"/($name)" $ctx))
	if $name != "auth" { $blocks = ($blocks | append (auth_location $ctx)) }
	$blocks = ($blocks | append (web_location $ctx))
	$blocks = ($blocks | append (login_location $ctx))
	if ($svc | get -o kurji | default false) {
		$blocks = ($blocks | append (kurji_locations $ctx))
	}
	server_block $name $"~^($name)" false (join_blocks $blocks) $ctx
}

# The front door: the box as one host, every slepau by path.
def front_host [ctx: record]: nothing -> string {
	let front = $ctx.routes.front
	mut blocks = [$"index home.html index.html;\nroot ($ctx.web)/($front.root);"]

	for page in ($front | get -o pages | default {} | transpose matcher file) {
		$blocks = ($blocks | append (page_block $page.matcher $page.file $ctx.web))
	}

	# [front].slepau, rendered as written: the `optional` marker does not
	# filter this (config/routes.toml's header) — a service this box doesn't
	# carry 502s here, and for lanli and progra that is the documented
	# honest answer.
	mut has_kurji = false
	for name in ($front | get -o slepau | default []) {
		let svc = ($ctx.routes.slepau | get $name)
		$blocks = ($blocks | append $"# ── ($name) ──\n(svc_locations $name $svc $"/($name)" $ctx)")
		if $name == "kurji" { $has_kurji = true }
	}
	if $has_kurji {
		$blocks = ($blocks | append (media_internal_include))
	}

	# The node's own routes: what the talebox binary answers for itself, on
	# [web].port. Both are decided from the record — runtime state, so
	# there is nothing to render — which is why the lane proxies instead of
	# duplicating the rule. A box running no node 502s here, like any proxy.
	let node_up = $"http://127.0.0.1:($ctx.routes.web.port + $ctx.offset)"
	let fed_stream = ($front | get -o fed_stream)
	if $fed_stream != null {
		# Exact, like every other stream location: it can't swallow a uri that
		# merely starts with it.
		$blocks = ($blocks | append $"# The federation wire \(slepau/talebox/src/fed.rs\): one authenticated
# websocket per peer pair, carrying doc/beacon/head/ping. The node's own,
# not a slepau's, so nginx stays a dumb TLS front and the door decides.
(stream_location $"= ($fed_stream)" $"($node_up)($fed_stream)")")
	}
	let release = ($front | get -o release)
	if $release != null {
		# The release lane: the signed channel head and the artifacts it names
		# (run.html, a phone's /release/apk, a desktop's bundle). Artifacts are
		# whole binaries, so they ride blob.part's streaming settings — nginx
		# must not spool a 25 MB download onto the pool's own disk on the way
		# past.
		$blocks = ($blocks | append $"# The release lane \(slepau/talebox/src/release.rs\): the signed channel head
# and the artifacts it names. The node's own — the head is runtime state —
# so the lane proxies and decides nothing, like the wire and the blob plane.
location ($release) {
	proxy_pass ($node_up);
	include sites/blob.part;
}")
	}
	let x = ($front | get -o x)
	if $x != null {
		$blocks = ($blocks | append $"# `/x/\{id\}` universal links: the door resolves the id from its own
# replica — prefix routing and page 307s retired with C4, so a blob's holder
# is the only 307 left. The doc decides, so this is proxied rather than rendered — one routing rule.
location ($x) {
	proxy_pass ($node_up);
	include sites/slepau.part;
}")
	}
	let directory = ($front | get -o directory)
	if $directory != null {
		$blocks = ($blocks | append $"# The directory \(slepau/talebox/src/directory.rs\): `/f/\{key\}` is the newest
# record this box holds for a family's 64-hex root key, and every box answers
# for its own root. Public because the record carries the key that verifies it,
# so the node decides and the lane stays a proxy; small request bodies, so the
# ordinary slepau settings rather than the blob plane's streaming ones.
location ($directory) {
	proxy_pass ($node_up);
	include sites/slepau.part;
}")
	}
	let pair = ($front | get -o pair)
	if $pair != null {
		$blocks = ($blocks | append $"# The pair page \(slepau/talebox/src/pair.rs\): `/pair?r=\{root\}&a=\{address\}` is
# what a phone's stock camera opens when it scans the keeper's pair code. No
# account yet, so the page is public and needs no JavaScript; the root key and
# the box's addresses it shows are already public in the record, so the node
# renders it and the lane proxies and decides nothing.
location ($pair) {
	proxy_pass ($node_up);
	include sites/slepau.part;
}")
	}

	# The node plane, same rule for the same reason: which box holds a blob,
	# and which box holds a dataset's pen, are runtime questions the placement
	# doc answers, so the lane proxies and decides nothing. Without these four a
	# federated box that advertises an *nginx* address — which is what
	# `scripts/fed.nu`'s ceremony writes — answers a peer's blob pull with a
	# 404, while a box advertising its own [web].port works fine. That
	# difference is invisible until the day a disk dies and the heal can't find
	# the bytes, or a campsite's held writes have nowhere to land.
	#
	# `sites/blob.part` and not `slepau.part`: a blob is up to 128 MiB and the
	# proxy must not spool it onto the pool's own disk on the way past. The
	# part says why at length, and a cargo of entries rides the same settings
	# rather than a second set nobody would keep in step.
	let blob_paths = (["blob" "holds" "claim" "union"] | each {|key| $front | get -o $key } | compact)
	if ($blob_paths | is-not-empty) {
		$blocks = ($blocks | append $"# The node plane: bytes by address \(slepau/talebox/src/blob.rs\) and entries by
# op id \(slepau/talebox/src/union.rs\). A holder pulls the ciphertext by address, a
# census asks who holds it, a claim says \"you hold this now\", and a union offers a
# journal to the box holding the pen. Node-key authenticated against the doc, so the
# door decides and this stays a proxy. Buffering is off here on purpose — see
# sites/blob.part.")
	}
	for path in $blob_paths {
		# A path ending in `/` takes an address after it and is a prefix; one
		# that doesn't is a single endpoint, matched exactly so it can't swallow
		# a uri that merely starts with it — the same discipline `/stream` gets.
		let matcher = if ($path | str ends-with "/") { $path } else { $"= ($path)" }
		$blocks = ($blocks | append $"location ($matcher) {
	proxy_pass ($node_up);
	include sites/blob.part;
}")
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

# lasna's relay: every `<proquint>.talebox` is a device down the tunnel.
def relay_host [ctx: record]: nothing -> string {
	let lasna = $ctx.routes.slepau.lasna
	let up = $"http://127.0.0.1:($lasna.relay.client)"
	# A *regex* here on purpose: what travels this server is another box's
	# whole path shape, so `/chunk/stream` and `/kurji/stream` upgrade too.
	let body = $"location / {
	proxy_pass ($up);
	include sites/slepau.part;
}
(stream_location '~ /stream$' $up)"
	let name = ('"~((?!lasna)' + (proquint_class) + '{5})\.talebox"')
	server_block "lasna_relay" $name false $body $ctx
}

# `config/nginx/nginx.conf`, adjusted for the flavor's capabilities.
def render_nginx_conf [ctx: record]: nothing -> string {
	mut conf = (open config/nginx/nginx.conf)
	if not $ctx.brotli {
		$conf = ($conf | str replace --all --regex '(?m)^load_module.*$' "# brotli_static module not installed; serving uncompressed assets")
	}
	if $ctx.unprivileged {
		# Default temp paths are http-context, so they can't ride along on `-g`.
		$conf = ($conf | str replace "http {" "http {
  client_body_temp_path logs/body;
  proxy_temp_path logs/proxy;
  fastcgi_temp_path logs/fastcgi;
  uwsgi_temp_path logs/uwsgi;
  scgi_temp_path logs/scgi;")
	}
	$conf
}

# Renders a whole nginx prefix directory for one flavor, and returns its path.
export def "nginx render" [
	flavor: string # dev, server, device or stack
	--out: string # where to write it (default: the flavor's own prefix; the dev lane's is .tmp/dev/nginx)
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
			web: $"($root)/web/dist_watch", front_name: "~^talebox",
			out: ".tmp/dev/nginx",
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
			front_name: ('"~^((?!lasna)' + (proquint_class) + '{5}\.)?talebox"'),
			out: "out/nginx_device",
		}
		"stack" => {
			listen: $routes.lanes.stack.nginx, lane: "stack", ipv6: true, ssl: false,
			subdomains: false, relay: false, access_log: false, unprivileged: true,
			web: $"($root)/web/dist", front_name: "~^talebox",
			out: ".tmp/nginx/stack",
		}
		# The two-node federation lane's doors (scripts/fed.nu). The `stack`
		# shape twice over on two offsets — same front door, same `/fed/stream`
		# and `/x/` proxies — because what the lane is testing is precisely that
		# the routing we ship carries a peer wire and a universal link.
		"fed_north" => {
			listen: $routes.lanes.fed_north.nginx, lane: "fed_north", ipv6: true, ssl: false,
			subdomains: false, relay: false, access_log: false, unprivileged: true,
			web: $"($root)/web/dist", front_name: "~^talebox",
			out: ".tmp/nginx/fed_north",
		}
		"fed_south" => {
			listen: $routes.lanes.fed_south.nginx, lane: "fed_south", ipv6: true, ssl: false,
			subdomains: false, relay: false, access_log: false, unprivileged: true,
			web: $"($root)/web/dist", front_name: "~^talebox",
			out: ".tmp/nginx/fed_south",
		}
		_ => { error make {msg: $"unknown nginx flavor '($flavor)'; try dev, server, device, stack, fed_north or fed_south"} }
	}

	let dir = ($out | default $base.out)
	let offset = ($offset | default (lane_offset $base.lane))
	let web_root = ($web | default $base.web)

	# Absolute: nginx resolves an alias against its prefix, not the service's cwd.
	#
	# The dev lane's aliases point at kurji's two folders inside the box's home
	# (`common::home::local("kurji")` and `home::cache("kurji")`). The home is
	# the lane's `TALEBOX_DATA`; unset — which is how `nginx check` renders
	# every flavor — it is the debug build's own default, `<workspace>/.tmp/node`
	# (`pool/src/home.rs::home`), so the render answers what the box would.
	let dev_data = ($env | get -o TALEBOX_DATA)
	let dev_home = (
		if ($dev_data | is-empty) { $"($root)/.tmp/node" } else { $dev_data | path expand }
	)
	let m_dir = ($media_dir | default (
		if $flavor == "dev" { $"($dev_home)/kurji" } else { "/srv/media" }
	))
	let m_cache = ($media_cache_dir | default (
		if $flavor == "dev" { $"($dev_home)/cache/kurji" } else { "/srv/media_cache" }
	))

	# A box without the module degrades instead of refusing to start: Parcel
	# writes an uncompressed twin beside every .br.
	let brotli_module = "/usr/lib/nginx/modules/ngx_http_brotli_static_module.so"
	let brotli = if $flavor in ["server" "device"] { true } else { ($brotli_module | path exists) }

	let ctx = {
		routes: $routes
		offset: $offset
		web: $web_root
		listen: ($listen | default ($base.listen + (lane_shift)))
		ipv6: $base.ipv6
		ssl: $base.ssl
		access_log: $base.access_log
		unprivileged: $base.unprivileged
		front_name: $base.front_name
		cert_dir: $routes.tls.cert_dir
		brotli: $brotli
		ports: (route_ports $base.lane)
	}

	# Only `sites/` is rewritten; `logs/` survives, because a running nginx's
	# pid file lives there and re-rendering under it is how `run_dev` reloads.
	rm -rf $"($dir)/sites"
	mkdir $"($dir)/sites" $"($dir)/logs"

	render_nginx_conf $ctx | save --force $"($dir)/nginx.conf"
	cp config/nginx/mime.types $"($dir)/mime.types"
	# Copied beside the output so `include sites/…` resolves under the prefix.
	cp config/nginx/parts/slepau.part $"($dir)/sites/slepau.part"
	cp config/nginx/parts/stream.part $"($dir)/sites/stream.part"
	cp config/nginx/parts/blob.part $"($dir)/sites/blob.part"

	let banner = $"# Rendered by scripts/nginx.nu from config/routes.toml \(flavor: ($flavor)\).\n# Do not edit — edit the table.\n"

	$"($banner)# The media plane: kurji's upload doors — the web's drop, the ingest
# batches, the sliced big ones. Included wherever the table sets `max_body`.
# Like blob.part, a buffering default here is a decision, not an inheritance:
#
#   client_max_body_size
#     The table's `max_body`. Clients bound a batch to 128 MiB, so even a
#     full request clears this with room.
#
#   proxy_request_buffering off
#     nginx's default spools every request body to a temp file
#     \(client_body_temp_path — logs/body\) and forwards it only once it is
#     whole. kurji streams what it receives and verifies on land, so the
#     spool buys nothing — it just writes every ingested byte twice to the
#     same disk the pool lives on. Hand the body over as it arrives. The
#     clients all announce a content-length; a chunked body would fall back
#     to the spool, which is nginx being careful, not a regression.
#
#   proxy_read_timeout / proxy_send_timeout
#     An ingest request is answered only after the door has sealed what it
#     received \(S0/S1\), and under a home ingest that outlasts nginx's 60s
#     default — the proxy would be the thing that gives up first on a box
#     that is working. The blob plane already matches the node's own
#     patience \(blob.part\); this matches the clients'
#     \(`client::batch`'s ingest floor, 300s\).
proxy_read_timeout 300s;
proxy_send_timeout 300s;
client_max_body_size ($routes.slepau.kurji.max_body);
proxy_request_buffering off;\n"
	| save --force $"($dir)/sites/media.part"

	$"($banner)# X-Accel-Redirect targets for the kurji service \(docs/kurji_planner.md\).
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

	# 0_ keeps the front door first: nginx globs sites/*.conf, first match wins.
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

# Runs an nginx against a rendered prefix — the one home of the
# `pid logs/nginx.pid` incantation (docs/dedup_2026-08-30.md 2.2): the
# rendered nginx.conf names no `pid`, and the compiled default is
# /run/nginx.pid, which needs root, so every lane pins it under the
# prefix's own logs/.
export def "nginx start" [
	prefix: string # a rendered prefix directory
	--reload # `-s reload` the one already running instead of starting fresh
	--foreground # `daemon off;` — `dev nginx`'s focused loop
	--check # `-t` only: parse and validate, start nothing
] {
	let p = ($prefix | path expand)
	mkdir $"($p)/logs"
	let g = ([(if $foreground { "daemon off;" } else { "" }) "pid logs/nginx.pid;"] | str join "")
	mut args = [-p $p -c nginx.conf -g $g]
	if $reload { $args = ($args | append [-s reload]) }
	if $check { $args = ($args | append "-t") }
	^nginx ...$args
}

# `nginx -t` on a rendered flavor, or on every flavor when none is named.
export def "nginx check" [flavor?: string] {
	if $flavor != null {
		let dir = (nginx render $flavor --quiet)
		nginx start $"($env.PWD)/($dir)" --check
		print $"[nginx] ($flavor) config is valid"
		return
	}

	for f in [dev server device stack fed_north fed_south] {
		# `nginx -t` really binds sockets and opens certificates, so the deployed
		# flavors are checked for shape: unprivileged port, no certbot files.
		let dir = (nginx render $f --out $".tmp/nginx/check_($f)" --listen 8999 --quiet)
		if $f == "server" {
			glob $"($dir)/sites/*.conf" | each {|file|
				open --raw $file
				| str replace --all --regex '(?m)^\s*ssl_certificate.*$' ""
				| str replace --all --regex '(?m)^(\s*listen [^;\n]*) ssl' '${1}'
				| save --force $file
			}
		}
		nginx start $"($env.PWD)/($dir)" --check
		print $"[nginx] ($f) ok"
	}
	for f in [dev server device stack fed_north fed_south] {
		rm -rf $".tmp/nginx/check_($f)"
	}
}
