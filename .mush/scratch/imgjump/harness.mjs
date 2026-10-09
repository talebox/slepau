#!/usr/bin/env node
/**
 * **The jump harness** — plays the real tavla log (the build's own compiler,
 * Parcel, over the real `Log.svelte` and its rows) with the bytes delayed over
 * CDP, and records the timeline of every element whose drawn height or position
 * changes after mount.
 *
 * Usage:
 *   node harness.mjs before            # snapshot HEAD's web tree, build, run
 *   node harness.mjs after             # snapshot the LIVE web tree, build, run
 *   node harness.mjs before --arms=delay,noDelay --views=1280x1600
 *
 * The page is loaded from `file://` (no port); the bytes for its own routes
 * (`/kurji/<id>`, `/tavla/charts/<f>.svg`) are answered by this file through
 * CDP's Fetch domain — immediately, after a delay, or failed once. Nothing is
 * served and no port is opened.
 */
import { execFileSync } from "node:child_process"
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, symlinkSync } from "node:fs"
import { createRequire } from "node:module"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

import { MANIFEST } from "./src/fixture.js"

const HERE = dirname(fileURLToPath(import.meta.url))
const WORKSPACE = resolve(HERE, "../../..")
const WEB = join(WORKSPACE, "web")
const TREES = join(HERE, "trees")
const SRC = join(HERE, "src")
const SHOTS = join(HERE, "shots")
const CHROME_WRAPPER = join(HERE, "chrome-wrapper.sh")
const OWNER_CHART = "/home/rubend/p/talebox/.tmp/dev/tavla/charts/dikof_navok.svg"

const CDP = join(WEB, "e2e/pixels/cdp.mjs")

const args = process.argv.slice(2)
const pass = args[0] === "after" ? "after" : "before"
const opt = (name, dflt) => {
	const a = args.find((x) => x.startsWith(`--${name}=`))
	return a ? a.slice(name.length + 3) : dflt
}
const ARMS = opt("arms", "cold,warm,known").split(",").filter(Boolean)
const VIEWS = opt("views", "412x900,1280x800")
	.split(",")
	.map((s) => s.split("x").map(Number))
const IMG_DELAY = Number(opt("delay", "700"))

/** An arm is a delay + whether the sizes cache is warm + whether the first
 *  chart ask is failed once. `d700` is the plain delayed-bytes arm; `warm` is
 *  a device that has seen these pictures many times; `failonce` is the variant
 *  where one image request is dropped. */
function arm_config(arm) {
	const m = /^d(\d+)$/.exec(arm)
	if (m) return { delay: Number(m[1]), warm: false, fail: false }
	if (arm === "cold") return { delay: IMG_DELAY, warm: false, fail: false }
	// `hslow`: the box's own answer is slower than the picture's bytes — the row
	// is drawn before the probe has answered, and the bytes paint first.
	if (arm === "hslow") return { delay: 400, head: 900, warm: false, fail: false }
	if (arm === "noDelay") return { delay: 0, warm: false, fail: false }
	if (arm === "failonce") return { delay: IMG_DELAY, warm: false, fail: true }
	// `warm`: the device's own memory of the pictures' shapes (`tavla:sizes`).
	if (arm === "warm") return { delay: IMG_DELAY, warm: true, fail: false, known: false }
	// `known`: the session already holds the box's answers — a device that has
	// opened this chat once in this page (the recording's second open on).
	if (arm === "known") return { delay: IMG_DELAY, warm: true, fail: false, known: true }
	return { delay: IMG_DELAY, warm: false, fail: false }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const log = (...a) => console.error("[harness]", ...a)

// ── the tree ────────────────────────────────────────────────────────
function sh(cmd, opts = {}) {
	log("$", cmd)
	return execFileSync("sh", ["-c", cmd], { stdio: "inherit", cwd: WORKSPACE, ...opts })
}

function prepare_tree() {
	const dir = join(TREES, pass)
	const webdir = join(dir, "web")
	if (pass === "before" && existsSync(join(webdir, "package.json"))) {
		log(`tree ${dir} already snapshotted; reusing`)
	} else {
		rmSync(dir, { recursive: true, force: true })
		mkdirSync(dir, { recursive: true })
		if (pass === "before") {
			// HEAD's web tree.
			execFileSync("sh", ["-c", `git archive HEAD web | tar -x -C ${JSON.stringify(dir)}`], {
				cwd: WORKSPACE,
				stdio: "inherit",
			})
		} else {
			// The LIVE working tree's web/ — the moment this pass runs.
			execFileSync(
				"rsync",
				[
					"-a",
					"--exclude",
					"node_modules",
					"--exclude",
					"dist",
					"--exclude",
					"dist_watch",
					"--exclude",
					".parcel-cache",
					`${WEB}/`,
					`${webdir}/`,
				],
				{ stdio: "inherit" }
			)
		}
	}
	if (!existsSync(join(webdir, "package.json"))) throw new Error(`no package.json in ${webdir}`)
	if (!existsSync(join(webdir, ".parcelrc"))) throw new Error(`no .parcelrc in ${webdir}`)
	// node_modules, the same install the live tree uses.
	const nm = join(webdir, "node_modules")
	if (!existsSync(nm)) symlinkSync(join(WEB, "node_modules"), nm)
	// the harness entry and the fake store, inside the tree.
	const app = join(webdir, "apps/tavla/__harness__")
	mkdirSync(app, { recursive: true })
	for (const f of ["entry.html", "entry.js", "fixture.js"]) cpSync(join(SRC, f), join(app, f))
	cpSync(join(SRC, "store.js"), join(webdir, "apps/tavla/store.js"))
	// **The harness needs its own Parcel target.** `web/package.json` carries a
	// `targets` table, and with one present Parcel builds only a named target —
	// an anonymous CLI entry silently emits nothing. So the harness entry is
	// declared as one (a change to the tree copy only, never the repo).
	const pkg_path = join(webdir, "package.json")
	const pkg = JSON.parse(readFileSync(pkg_path, "utf8"))
	pkg.targets = pkg.targets ?? {}
	pkg.targets.harness = {
		source: "apps/tavla/__harness__/entry.html",
		distDir: "./apps/tavla/__harness__/dist",
		publicUrl: ".",
	}
	writeFileSync(pkg_path, JSON.stringify(pkg, null, 2))
	return webdir
}

// ── the bytes ───────────────────────────────────────────────────────
function make_bytes() {
	const require = createRequire(join(WEB, "package.json"))
	const sharp = require("sharp")
	let svg
	if (existsSync(OWNER_CHART)) svg = readFileSync(OWNER_CHART)
	else
		svg = Buffer.from(
			`<svg width="800" height="480" viewBox="0 0 800 480" xmlns="http://www.w3.org/2000/svg"><rect width="800" height="480" fill="none"/><text x="20" y="40" font-family="Roboto" font-size="18" fill="currentColor">Vibe check</text></svg>`
		)
	// The audio strips need bytes a browser can *decode*, or `loadedmetadata`
	// never lands and the `strip-time` span it gates is never measured. Two
	// silent files off ffmpeg (`media/tone.ogg`, `tone.flac`), read once.
	const audio = {
		ogg: readFileSync(join(HERE, "media/tone.ogg")),
		flac: readFileSync(join(HERE, "media/tone.flac")),
	}
	const cache = new Map()
	async function png_bytes(w, h) {
		const k = `${w}x${h}`
		if (!cache.has(k))
			cache.set(
				k,
				await sharp({
					create: { width: w, height: h, channels: 3, background: { r: 60, g: 90, b: 130 } },
				})
					.png()
					.toBuffer()
			)
		return cache.get(k)
	}
	return { svg, png_bytes, audio }
}

function media_of(pathname) {
	if (!pathname) return null
	if (/^\/kurji\//.test(pathname) || /^\/tavla\/charts\//.test(pathname)) return true
	return false
}

// ── the run ─────────────────────────────────────────────────────────
async function run_one({ webdir, arm, view, bytes }) {
	const cfg = arm_config(arm)
	process.env.PIXELS_CHROME = CHROME_WRAPPER
	const { launch, open_page } = await import(CDP)
	const profile = join(HERE, "profiles", `${pass}-${arm}-${view[0]}x${view[1]}`)
	rmSync(profile, { recursive: true, force: true })
	const browser = await launch({ profile })
	const page = await open_page(browser)
	const net = []
	const failed_once = new Set()

	const b64 = (buf) => Buffer.from(buf).toString("base64")

	page.conn.on("Fetch.requestPaused", (p, sid) => {
		if (sid !== page.sessionId) return
		const rid = p.requestId
		const url = p.request.url
		const pathname = url.startsWith("file://") ? url.slice("file://".length) : url
		const qs = pathname.indexOf("?")
		const path_only = qs >= 0 ? pathname.slice(0, qs) : pathname
		if (!media_of(path_only)) {
			page.cmd("Fetch.continueRequest", { requestId: rid }).catch(() => {})
			return
		}
		const idm = /^\/kurji\/([^/?#]+)/.exec(path_only)
		const id = idm ? decodeURIComponent(idm[1]) : null
		const man = id ? MANIFEST[id] : null
		const is_svg = path_only.startsWith("/tavla/charts/") || id === "hofos_vodit_fahol_zalat"
		const is_video = !!man && man.kind === "video"
		const is_audio = !!man && man.kind === "audio"
		/** The type kurji's own `HEAD` answers with — off the bytes it sniffs,
		 *  not the name (`slepau/kurji/src/ends.rs`). */
		const mime_of = () => {
			if (is_video) return "video/mp4"
			if (is_audio) return man.audio === "ogg" ? "audio/ogg" : "audio/flac"
			if (is_svg) return "image/svg+xml"
			if (man?.kind === "txt") return "text/plain"
			return "image/png"
		}

		const fulfill = async (delay) => {
			await sleep(delay)
			try {
				if (p.request.method === "HEAD") {
					const headers = [
						{ name: "content-type", value: mime_of() },
						{ name: "content-length", value: String(man?.size ?? 12345) },
						{ name: "access-control-allow-origin", value: "*" },
					]
					// kurji's own drawn shape for a record (`db::probe::Probe::dims`),
					// which the fix's `lib/kinds.js` reads: the box a fresh device
					// reserves from, before any bytes.
					if (man && man.w > 0 && man.h > 0) {
						headers.push(
							{ name: "x-media-width", value: String(man.w) },
							{ name: "x-media-height", value: String(man.h) }
						)
					}
					await page.cmd("Fetch.fulfillRequest", {
						requestId: rid,
						responseCode: 200,
						responseHeaders: headers,
						body: "",
					})
					net.push({ at: Date.now(), url: path_only, method: "HEAD", action: "head", after: delay })
					return
				}
				let body
				let type
				if (is_svg) {
					body = b64(bytes.svg)
					type = "image/svg+xml"
				} else if (is_audio) {
					body = b64(bytes.audio[man.audio])
					type = mime_of()
				} else {
					const w = man?.w ?? 480
					const h = man?.h ?? 320
					body = b64(await bytes.png_bytes(w, h))
					type = mime_of()
				}
				await page.cmd("Fetch.fulfillRequest", {
					requestId: rid,
					responseCode: 200,
					responseHeaders: [
						{ name: "content-type", value: type },
						{ name: "access-control-allow-origin", value: "*" },
					],
					body,
				})
				net.push({
					at: Date.now(),
					url: path_only,
					method: p.request.method,
					action: "fulfilled",
					type,
					after: delay,
				})
			} catch (e) {
				net.push({ at: Date.now(), url: path_only, action: "error", why: String(e.message) })
			}
		}

		// The fail-once arm: the first ask for the old-route chart is dropped —
		// the "fetch fails once" variant.
		if (cfg.fail && path_only === "/tavla/charts/dikof_navok.svg" && !failed_once.has(path_only)) {
			failed_once.add(path_only)
			net.push({ at: Date.now(), url: path_only, method: p.request.method, action: "failedOnce" })
			page.cmd("Fetch.failRequest", { requestId: rid, errorReason: "Failed" }).catch(() => {})
			return
		}

		const effective = p.request.method === "HEAD" ? (cfg.head ?? 0) : cfg.delay
		net.push({ at: Date.now(), url: path_only, method: p.request.method, action: "paused" })
		fulfill(effective)
	})

	await page.cmd("Fetch.enable", {
		patterns: [{ urlPattern: "*", requestStage: "Request" }],
	})
	await page.set_viewport({ width: view[0], height: view[1] })

	const warm = cfg.warm ? "&warm=1" : ""
	const known = cfg.known ? "&known=1" : ""
	const file = join(webdir, "apps/tavla/__harness__/dist/entry.html")
	const url = `file://${file}?arm=${arm}${warm}${known}`
	log(
		`run ${pass}/${arm} ${view[0]}x${view[1]}${cfg.warm ? " (warm sizes)" : ""}${
			cfg.known ? " (kinds known)" : ""
		}`
	)
	await page.goto(url)
	await page.waitFor("window.__frames && window.__frames.length > 0", "mount", 15000)
	// The shot while the bytes are still in flight, and one just after they land.
	const clip = process.env.CLIP
		? { x: 0, y: Number(process.env.CLIP.split(",")[0]), width: view[0], height: Number(process.env.CLIP.split(",")[1]) }
		: undefined
	const shot_at = async (tag, at) => {
		const t = at - Date.now()
		if (t > 0) await sleep(t)
		if (process.env.SCROLL)
			await page.eval(`(() => {
				const l = document.querySelector(".log")
				l.scrollTop = ${Number(process.env.SCROLL)}
				return new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
			})()`)
		const at_ms = Date.now() - mount_at
		const png = await page.screenshot(clip)
		log(`  shot ${tag} at t=${Math.round(at_ms)}ms`)
		const f = join(SHOTS, `${pass}-${arm}-${view[0]}x${view[1]}-${tag}.png`)
		writeFileSync(f, png)
		return f
	}
	const mount_at = Date.now()
	let shot = null
	const timed = (process.env.SHOT_TIMES ?? "").split(",").filter(Boolean)
	for (const t of timed) shot = await shot_at(`t${t}`, mount_at + Number(t))
	if (process.env.RECORD)
		for (let i = 0; i < 16; i++) await shot_at(`rec${String(i).padStart(2, "0")}`, mount_at + 70 * i)
	if (!timed.length) {
		shot = await shot_at("pre", mount_at + Math.max(120, cfg.delay - 450))
		await shot_at("paint", mount_at + cfg.delay + 150)
	}
	// …and the rest of the timeline.
	await page.waitFor("window.__done === true", "timeline done", 15000)
	const frames = await page.eval("window.__frames")
	const descs = await page.eval("window.__descs")
	const t0 = await page.eval("window.__t0")
	const tend = await page.eval("window.__tend")
	browser.close()
	return { arm, view, delay: cfg.delay, warm: cfg.warm, frames, descs, net, t0, tend, shot }
}

// ── main ────────────────────────────────────────────────────────────
const webdir = prepare_tree()
log("building…")
sh(`./node_modules/.bin/parcel build --target harness --no-source-maps`, { cwd: webdir })

const bytes = make_bytes()
mkdirSync(SHOTS, { recursive: true })
const out = { pass, commit: null, built_at: new Date().toISOString(), img_delay_ms: IMG_DELAY, runs: [] }
try {
	out.commit = execFileSync("git", ["rev-parse", "HEAD"], { cwd: WORKSPACE }).toString().trim()
} catch {}

for (const arm of ARMS) {
	for (const view of VIEWS) {
		const r = await run_one({ webdir, arm, view, bytes })
		out.runs.push(r)
		log(
			`  ${r.frames.length} frames, ${r.descs.length} elements tracked, last t=${r.frames.at(-1)?.t?.toFixed?.(0)}ms`
		)
	}
}

const dest = join(HERE, `timeline-${pass}.json`)
writeFileSync(dest, JSON.stringify(out, null, 1))
log("wrote", dest)
console.log(dest)
