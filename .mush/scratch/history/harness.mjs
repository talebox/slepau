#!/usr/bin/env node
/**
 * **The history panel's pose fixture — tree prep and build.**
 *
 *   node harness.mjs before      # `git archive HEAD web` → today's shape
 *   node harness.mjs after       # the live `web/` → the panel this branch builds
 *
 * Each pass gets its own copy of the web tree under `.tmp/history-trees/<pass>/`
 * (never the repo's own), with three things inside the copy:
 *
 * 1. `apps/chunk/store.js` → the fake (`../store` from `History.svelte`; the
 *    real one opens a socket). `is_touch$` is the real store's own.
 * 2. `apps/chunk/fixture.js` → the one note's steps;
 * 3. `apps/chunk/__harness__/` → the entry page (`entry.html`, this pass's
 *    `entry.js`, the two panel wrappers, the frame copy and the measure).
 *
 * Then the repo's own Parcel builds that one target. **No server, no port**:
 * `shoot.mjs` serves the `dist/` over CDP's Fetch domain.
 */
import { execFileSync } from "node:child_process"
import {
	cpSync,
	existsSync,
	mkdirSync,
	readFileSync,
	rmSync,
	symlinkSync,
	writeFileSync,
} from "node:fs"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

const HERE = dirname(fileURLToPath(import.meta.url))
const WORKSPACE = resolve(HERE, "../../..")
const WEB = join(WORKSPACE, "web")
const TREES = join(WORKSPACE, ".tmp/history-trees")
const SRC = join(HERE, "src")

const pass = process.argv[2] === "after" ? "after" : "before"
const log = (...a) => console.error(`[${pass}]`, ...a)

export const webdir_of = (p) => join(TREES, p, "web")

const dir = join(TREES, pass)
const webdir = webdir_of(pass)
rmSync(dir, { recursive: true, force: true })
mkdirSync(webdir, { recursive: true })

if (pass === "before") {
	log("git archive HEAD web")
	execFileSync("sh", ["-c", `git archive HEAD web | tar -x -C ${JSON.stringify(dir)}`], {
		cwd: WORKSPACE,
		stdio: "inherit",
	})
} else {
	log("copying the live web/")
	execFileSync(
		"sh",
		[
			"-c",
			`tar -c --exclude=node_modules --exclude=dist --exclude=dist_watch ` +
				`--exclude=.parcel-cache -C ${JSON.stringify(WEB)} . | tar -x -C ${JSON.stringify(webdir)}`,
		],
		{ stdio: "inherit" },
	)
}

if (!existsSync(join(webdir, "package.json"))) throw new Error(`no package.json in ${webdir}`)
const nm = join(webdir, "node_modules")
if (!existsSync(nm)) symlinkSync(join(WEB, "node_modules"), nm)

// the fakes and the harness page, inside the copy
cpSync(join(SRC, "store.js"), join(webdir, "apps/chunk/store.js"))
cpSync(join(SRC, "fixture.js"), join(webdir, "apps/chunk/fixture.js"))
const app = join(webdir, "apps/chunk/__harness__")
mkdirSync(app, { recursive: true })
for (const f of ["entry.html", "Panel.svelte", "PanelBefore.svelte", "frame.js", "fixture.js"])
	cpSync(join(SRC, f), join(app, f))
cpSync(join(SRC, `entry.${pass}.js`), join(app, "entry.js"))

const pkg_path = join(webdir, "package.json")
const pkg = JSON.parse(readFileSync(pkg_path, "utf8"))
pkg.targets = pkg.targets ?? {}
pkg.targets.harness = {
	source: "apps/chunk/__harness__/entry.html",
	distDir: "./apps/chunk/__harness__/dist",
	publicUrl: ".",
}
writeFileSync(pkg_path, JSON.stringify(pkg, null, 2))

log("building…")
execFileSync("./node_modules/.bin/parcel", ["build", "--target", "harness", "--no-source-maps"], {
	cwd: webdir,
	stdio: "inherit",
})
const out = join(webdir, "apps/chunk/__harness__/dist/entry.html")
if (!existsSync(out)) throw new Error(`parcel emitted nothing at ${out}`)
log("built", out)
console.log(out)
