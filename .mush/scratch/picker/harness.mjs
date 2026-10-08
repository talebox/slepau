#!/usr/bin/env node
/**
 * **The picker harness's tree prep and build.**
 *
 *   node harness.mjs before     # `git archive bc312ef9 web` → build
 *   node harness.mjs after      # rsync the LIVE web/ → build
 *
 * Each pass gets its own copy of the web tree under `.tmp/picker-trees/<pass>/`
 * (never the repo's own), with two things replaced **inside that copy**:
 *
 * 1. `apps/kurji/store.js` → the harness's fake (the picker reads `db`,
 *    `home_id$`, `views$`; `Media.svelte` reads `query_from_uri`/`make_query`);
 * 2. `apps/chunk/__harness__/` → the entry page (`src/entry.html`, the pass's
 *    `entry.js`, `fixture.js` beside the fake store);
 * 3. a `targets.harness` row in `web/package.json` — with a `targets` table
 *    present Parcel builds only a named target, and an anonymous CLI entry
 *    silently emits nothing.
 *
 * Nothing else of chunk's is stubbed: the picker is one component
 * (`comps/MediaPicker.svelte`) and chunk's own store is not in its closure.
 *
 * Then the repo's own Parcel builds that one target. No server, no port.
 */
import { execFileSync } from "node:child_process"
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

const HERE = dirname(fileURLToPath(import.meta.url))
const WORKSPACE = resolve(HERE, "../../..")
const WEB = join(WORKSPACE, "web")
const TREES = join(WORKSPACE, ".tmp/picker-trees")
const SRC = join(HERE, "src")
/** The old tree this harness compares against — the picker's parent commit. */
const BEFORE = "bc312ef9"

const pass = process.argv[2] === "after" ? "after" : "before"
const log = (...a) => console.error(`[${pass}]`, ...a)

export const webdir_of = (p) => join(TREES, p, "web")

function sh(cmd, cwd) {
	log("$", cmd)
	return execFileSync("sh", ["-c", cmd], { stdio: "inherit", cwd })
}

function prepare() {
	const dir = join(TREES, pass)
	const webdir = webdir_of(pass)
	rmSync(dir, { recursive: true, force: true })
	mkdirSync(webdir, { recursive: true })
	if (pass === "before") {
		execFileSync("sh", ["-c", `git archive ${BEFORE} web | tar -x -C ${JSON.stringify(dir)}`], {
			cwd: WORKSPACE,
			stdio: "inherit",
		})
	} else {
		// The LIVE tree, the moment this runs: this worktree holds the rebuild.
		execFileSync(
			"rsync",
			[
				"-a",
				"--exclude", "node_modules",
				"--exclude", "dist",
				"--exclude", "dist_watch",
				"--exclude", ".parcel-cache",
				`${WEB}/`,
				`${webdir}/`,
			],
			{ stdio: "inherit" }
		)
	}
	if (!existsSync(join(webdir, "package.json"))) throw new Error(`no package.json in ${webdir}`)
	if (!existsSync(join(webdir, ".parcelrc"))) throw new Error(`no .parcelrc in ${webdir}`)
	const nm = join(webdir, "node_modules")
	if (!existsSync(nm)) symlinkSync(join(WEB, "node_modules"), nm)

	// the harness page and the fakes, inside the copy
	const app = join(webdir, "apps/chunk/__harness__")
	mkdirSync(app, { recursive: true })
	cpSync(join(SRC, "entry.html"), join(app, "entry.html"))
	cpSync(join(SRC, pass === "after" ? "entry.after.js" : "entry.before.js"), join(app, "entry.js"))
	cpSync(join(SRC, "fixture.js"), join(webdir, "apps/kurji/fixture.js"))
	cpSync(join(SRC, "store.kurji.js"), join(webdir, "apps/kurji/store.js"))

	const pkg_path = join(webdir, "package.json")
	const pkg = JSON.parse(readFileSync(pkg_path, "utf8"))
	pkg.targets = pkg.targets ?? {}
	pkg.targets.harness = {
		source: "apps/chunk/__harness__/entry.html",
		distDir: "./apps/chunk/__harness__/dist",
		publicUrl: ".",
	}
	writeFileSync(pkg_path, JSON.stringify(pkg, null, 2))
	return webdir
}

const webdir = prepare()
log("building…")
sh("./node_modules/.bin/parcel build --target harness --no-source-maps", webdir)
const out = join(webdir, "apps/chunk/__harness__/dist/entry.html")
if (!existsSync(out)) throw new Error(`parcel emitted nothing at ${out}`)
log("built", out)
console.log(out)
