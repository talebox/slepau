#!/usr/bin/env node
// Build play's bundle into a scratch dist dir, never the owner's lane.
//
// Why this exists: Parcel's CLI `--dist-dir` does NOT override a target's own
// `distDir`, and play's is pinned to `web/dist_watch/play` (the owner's served
// tree). So: borrow the target's distDir for one build, then put package.json
// back — and, for a probe build, put the one-file entry away too. The room's
// own tree is left exactly as it was.
//
// `probe` mounts Audio alone, because the app's router (basepath "/play") can
// never match a file:// pathname — and the room is a WHOLE room, so the real
// /play/audio page is body > #app > the room, which is what this mounts.
import { readFileSync, writeFileSync, rmSync } from "node:fs"
import { execFileSync } from "node:child_process"
import { resolve, dirname } from "node:path"
import { fileURLToPath } from "node:url"

const here = dirname(fileURLToPath(import.meta.url))
const root = resolve(here, "../..")
const pkg = resolve(root, "web/package.json")
const args = process.argv.slice(2)
const probe = args[0] === "probe"
const out = resolve(args[probe ? 1 : 0] ?? here)
const target = probe ? "probe" : "play"
const source = probe ? "apps/play/probe.html" : "apps/play/index.html"

const PROBE = `<!doctype html>
<html lang="en">
<head>
	<title>Audio probe</title>
	<meta charset="UTF-8" />
	<meta name="viewport" content="width=device-width, height=device-height, initial-scale=1.0;" />
	<link rel="stylesheet" href="npm:@styles/water.css">
	<link rel="stylesheet" href="npm:@styles/index.css">
</head>
<body>
	<div id="app"></div>
	<script type="module">
		globalThis.HOSTS ??= Object.fromEntries(
			["auth", "chunk", "kurji", "vreji"].map((n) => [n, { href: \`/\${n}/\` }])
		)
		import Audio from "./Audio.svelte"
		new Audio({ target: document.getElementById("app") })
	</script>
</body>
</html>
`

const entry = resolve(root, "web", source)
const original = readFileSync(pkg, "utf8")
try {
	if (probe) writeFileSync(entry, PROBE)
	const json = JSON.parse(original)
	json.targets[target] = { source: [source], distDir: out, publicUrl: "./" }
	writeFileSync(pkg, JSON.stringify(json, null, "\t") + "\n")
	execFileSync(
		resolve(root, "web/node_modules/.bin/parcel"),
		["build", "--target", target, "--public-url", "./", "--no-source-maps"],
		{ cwd: resolve(root, "web"), stdio: "inherit" }
	)
} finally {
	writeFileSync(pkg, original)
	if (probe) rmSync(entry, { force: true })
}
console.log(`built ${target} into ${out}`)
