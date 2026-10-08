#!/usr/bin/env node
/**
 * **The harness's tree prep and build** — two arms, two copies of `web/`,
 * neither of them the repo's own.
 *
 *   node harness.mjs before   # `git archive 337c5813 web` → .tmp/x363/before
 *   node harness.mjs after    # rsync the live web/      → .tmp/x363/after
 *   node harness.mjs          # both
 *
 * Each copy gets, **inside the copy only**:
 *
 * 1. the fakes: `apps/chunk/store.js` (the chunk wire, reduced),
 *    `apps/kurji/store.js` + `apps/kurji/fixture.js` (the picker harness's own
 *    fabricated library, reused verbatim);
 * 2. the small stubs whose real modules drag a world in that is not under
 *    test (`common/routing`, `@stores/{notifications,status,user}`);
 * 3. the one-line stub for the child components `Edit.svelte` imports but this
 *    harness never mounts (`ChunkDetails`, `FieldEditor`, `TableHTML`,
 *    `UserPhotos`, `Resolve`);
 * 4. the entry page (`apps/chunk/__harness__/entry.html` + `entry.js`) and a
 *    named `targets.harness` row in the copy's `package.json` — with a
 *    `targets` table present Parcel builds only a named target.
 *
 * Everything under test is the tree's own file, untouched: `pages/Edit.svelte`,
 * `pages/History.svelte`, `comps/MediaPicker.svelte`, `common/comps/Emojis.svelte`,
 * `common/comps/Modal.svelte`, `common/comps/Takeover.svelte`,
 * `common/stores/chrome.js`, kurji's `Media.svelte`.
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
const TREES = join(WORKSPACE, ".tmp/x363")
const SRC = join(HERE, "src")
/** The "today" arm: the commit under test's parent. */
const BEFORE = "337c5813"

export const webdir_of = (p) => join(TREES, p, "web")
export const dist_of = (p) =>
	join(webdir_of(p), "apps/chunk/__harness__/dist/entry.html")

const log = (...a) => console.error("[harness]", ...a)
const sh = (cmd, cwd) => execFileSync("sh", ["-c", cmd], { stdio: "inherit", cwd })

function prepare(pass) {
	const dir = join(TREES, pass)
	const webdir = webdir_of(pass)
	rmSync(dir, { recursive: true, force: true })
	mkdirSync(dir, { recursive: true })
	if (pass === "before") {
		sh(`git archive ${BEFORE} web | tar -x -C ${JSON.stringify(dir)}`, WORKSPACE)
	} else {
		sh(
			`rsync -a --exclude node_modules --exclude dist --exclude dist_watch --exclude .parcel-cache ${JSON.stringify(WEB + "/")} ${JSON.stringify(webdir + "/")}`,
			WORKSPACE,
		)
	}
	if (!existsSync(join(webdir, "package.json"))) throw new Error(`no package.json in ${webdir}`)
	if (!existsSync(join(webdir, ".parcelrc"))) throw new Error(`no .parcelrc in ${webdir}`)
	const nm = join(webdir, "node_modules")
	if (!existsSync(nm)) symlinkSync(join(WEB, "node_modules"), nm)

	// 1. the fakes
	cpSync(join(SRC, "fixture.js"), join(webdir, "apps/kurji/fixture.js"))
	cpSync(join(SRC, "store.kurji.js"), join(webdir, "apps/kurji/store.js"))
	cpSync(join(SRC, "store.chunk.js"), join(webdir, "apps/chunk/store.js"))
	// 2. the small stubs
	cpSync(join(SRC, "stub.routing.js"), join(webdir, "common/routing/index.js"))
	cpSync(join(SRC, "stub.notifications.ts"), join(webdir, "common/stores/notifications.ts"))
	cpSync(join(SRC, "stub.status.ts"), join(webdir, "common/stores/status.ts"))
	cpSync(join(SRC, "stub.user.ts"), join(webdir, "common/stores/user.ts"))
	// 3. the unused children
	for (const rel of [
		"apps/chunk/comps/ChunkDetails.svelte",
		"apps/chunk/comps/FieldEditor.svelte",
		"apps/chunk/comps/TableHTML.svelte",
		"apps/chunk/comps/UserPhotos.svelte",
		"common/comps/Resolve.svelte",
	])
		cpSync(join(SRC, "stub.svelte"), join(webdir, rel))
	// 4. the entry page and the target row
	const app = join(webdir, "apps/chunk/__harness__")
	mkdirSync(app, { recursive: true })
	cpSync(join(SRC, "entry.html"), join(app, "entry.html"))
	cpSync(join(SRC, "entry.js"), join(app, "entry.js"))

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

function build(pass) {
	const webdir = prepare(pass)
	log(`${pass}: building ${webdir} …`)
	sh("./node_modules/.bin/parcel build --target harness --no-source-maps", webdir)
	const out = dist_of(pass)
	if (!existsSync(out)) throw new Error(`parcel emitted nothing at ${out}`)
	log(`${pass}: built`, out)
	return out
}

const arg = process.argv[2]
const passes = arg === "before" || arg === "after" ? [arg] : ["before", "after"]
const out = {}
for (const p of passes) out[p] = build(p)
console.log(JSON.stringify(out, null, 2))
