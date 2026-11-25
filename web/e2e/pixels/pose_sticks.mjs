#!/usr/bin/env node
/**
 * **Scratch repro** — "making a browser tab a screen doesn't stick: a reload
 * briefly makes it a screen and then it comes back as a hand" (the owner).
 *
 * Not a lane yet: it raises the pixel stack, walks the owner's exact steps with
 * an instrumented page, and prints the per-frame log that says who flipped the
 * pose and when. Run from the repo root:
 *
 *   node web/e2e/pixels/pose_sticks.mjs
 *   node web/e2e/pixels/pose_sticks.mjs --ghost   # the box holds an old word
 *                                                 # of this device's own
 *   node web/e2e/pixels/pose_sticks.mjs --ghost --live   # …and then a new one
 *   node web/e2e/pixels/pose_sticks.mjs --base http://talebox.localhost:8123 --keep
 */
import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch, open_page, wait_for } from "./cdp.mjs";
import { be } from "./pair.mjs";
import { login } from "./seed.mjs";

const ROOT = resolve(fileURLToPath(new URL("../../../", import.meta.url)));
const OUT = "/home/rubend/p/talebox/.tmp/pixels/pose-sticks";
const STACK_DIR = "/home/rubend/p/talebox/.tmp/pixels/stack";
const PAGE = "http://talebox.localhost:8123";
const USER = { user: "alice", pass: "alice-pass-1" };
const SCREEN = "nunup-batun-pose";
const HAND = "hahad-bodop-pose";

const arg = (name, fallback = null) => {
	const i = process.argv.indexOf(name);
	return i < 0 ? fallback : process.argv[i + 1] ?? true;
};
const KEEP = process.argv.includes("--keep");

const nu = (script, what) => {
	const r = spawnSync("nu", ["-c", script], { cwd: ROOT, encoding: "utf8", maxBuffer: 1 << 28 });
	if (r.status !== 0) throw new Error(`${what} failed (${r.status}):\n${r.stdout}\n${r.stderr}`);
	return r.stdout;
};

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/**
 * **The instrument.** Before every document: a storage-write hook (with the
 * stack that wrote), a document counter, a frame sampler of the body's pose,
 * and — once the bundle names the store — the store's own `set` and `turn`/
 * `boot` calls with their stacks. Everything accumulates in `localStorage` so a
 * reload does not take the log with it.
 */
const INSTRUMENT = String.raw`(() => {
	const LOG = "__pose_log";
	const read = () => { try { return JSON.parse(localStorage.getItem(LOG) || "[]") } catch (e) { return [] } };
	const add = (row) => {
		try {
			const all = read();
			all.push(row);
			if (all.length > 6000) all.splice(0, all.length - 6000);
			localStorage.setItem(LOG, JSON.stringify(all));
		} catch (e) {}
	};
	let docs = 1;
	try {
		docs = (parseInt(sessionStorage.getItem("__pose_docs") || "0", 10) || 0) + 1;
		sessionStorage.setItem("__pose_docs", String(docs));
	} catch (e) {}
	add({ ms: 0, doc: docs, what: "document", at: Math.round(performance.timeOrigin) });

	const trace = () => {
		try { throw new Error("t") } catch (e) {
			return String(e.stack || "").split("\n").slice(2, 9)
				.map((l) => l.trim().replace(/^at\s+/, "")).join(" <- ");
		}
	};

	const put = Storage.prototype.setItem;
	Storage.prototype.setItem = function (k, v) {
		if (String(k) !== LOG && String(k) !== "__pose_docs")
			add({ ms: Math.round(performance.now()), doc: docs, what: "setItem", key: String(k), value: String(v), from: trace() });
		return put.call(this, k, v);
	};

	let stores = null;
	const reach = async () => {
		const key = Object.keys(window).find((k) => /^parcelRequire/.test(k));
		if (!key) return null;
		const req = window[key];
		for (const src of [...document.scripts].map((s) => s.src).filter(Boolean)) {
			let text = "";
			try { text = await (await fetch(src)).text() } catch (e) { continue }
			const at = text.indexOf('"talebox:pose"');
			if (at < 0) continue;
			const ids = [...text.slice(0, at).matchAll(/[A-Za-z_$][\w$]*\("([^"]+)",function\(/g)];
			for (const id of ids.reverse()) {
				try {
					const m = req(id[1]);
					if (m && m.pose$ && m.word$ && m.pose$.subscribe) return m;
				} catch (e) {}
			}
		}
		return null;
	};
	const hook = () => {
		reach().then((m) => {
			if (!m || stores) return;
			stores = m;
			const wrap = (store, name) => {
				const set = store.set;
				store.set = function (v) {
					add({ ms: Math.round(performance.now()), doc: docs, what: "set", store: name, value: v, from: trace() });
					return set(v);
				};
				store.subscribe((v) => add({ ms: Math.round(performance.now()), doc: docs, what: "value", store: name, value: v }));
			};
			wrap(m.pose$, "pose$");
			wrap(m.word$, "word$");
			for (const fn of ["boot", "turn"]) {
				const was = m[fn];
				if (typeof was !== "function") continue;
				try {
					m[fn] = function (...args) {
						add({ ms: Math.round(performance.now()), doc: docs, what: "call", fn, args });
						return was.apply(this, args);
					};
				} catch (e) { add({ ms: Math.round(performance.now()), doc: docs, what: "nofn", fn, why: String(e) }) }
			}
			add({ ms: Math.round(performance.now()), doc: docs, what: "hooked" });
		});
	};
	const tries = setInterval(hook, 25);
	setTimeout(() => clearInterval(tries), 10000);

	const now = () => {
		const island = document.getElementById("island");
		let pose = null, word = null;
		if (stores) {
			stores.pose$.subscribe((v) => (pose = v))();
			stores.word$.subscribe((v) => (word = v))();
		}
		let kept = null;
		try { kept = localStorage.getItem("talebox:pose") } catch (e) {}
		return {
			vidni: document.body ? document.body.hasAttribute("data-vidni") : null,
			island: island ? getComputedStyle(island).display : null,
			children: island ? island.children.length : null,
			kept, pose, word,
		};
	};
	let last = "";
	const sample = () => {
		const s = now();
		const said = JSON.stringify(s);
		if (said !== last) {
			last = said;
			add({ ms: Math.round(performance.now()), doc: docs, what: "frame", ...s });
		}
	};
	const raf = () => { sample(); requestAnimationFrame(raf) };
	requestAnimationFrame(raf);
	addEventListener("pagehide", () => add({ ms: Math.round(performance.now()), doc: docs, what: "pagehide" }));
	addEventListener("beforeunload", () => add({ ms: Math.round(performance.now()), doc: docs, what: "beforeunload" }));
})()`;

const ROW = `(() => {
	const strip = [...document.querySelectorAll("section.strip")].find(
		(s) => s.querySelector("h2")?.textContent.trim() === "Screen"
	);
	const seg = [...(strip?.querySelectorAll(".seg button") ?? [])];
	return {
		present: !!strip,
		said: strip?.querySelector(".row > span")?.textContent.trim() ?? "",
		pressed: seg.filter((b) => b.getAttribute("aria-pressed") === "true").map((b) => b.textContent.trim()),
	};
})()`;

const snapshot = (page) =>
	page.eval(`(() => {
		const island = document.getElementById("island");
		return {
			href: location.href,
			vidni: document.body.hasAttribute("data-vidni"),
			island: island ? getComputedStyle(island).display : null,
			mounted: !!document.querySelector("#island > *"),
			word: localStorage.getItem("talebox:pose"),
			device: localStorage.getItem("talebox:device"),
			gear: !!document.querySelector(".vidni svg.gear"),
		};
	})()`);

async function main() {
	mkdirSync(OUT, { recursive: true });
	const report = { page: PAGE, attempts: {}, logs: {} };
	let stack = null;
	let base = arg("--base");
	if (!base) {
		console.log("[pose] stack up…");
		const out = nu(
			`source scripts/source.nu\nstack up --dir '${STACK_DIR}' --label 'pose-sticks' ` +
				`--seed '${USER.user}:${USER.pass}' --services 'auth,chunk,kurji' | to json -r`,
			"stack up",
		);
		stack = JSON.parse(out.trim().split("\n").filter((l) => l.trim()).pop());
		base = stack.node;
		console.log(`[pose] stack up at ${base} (${stack.dir})`);
	}
	const token = await login(base, USER.user, USER.pass);
	const profile = join(OUT, ".chrome-profile");
	const browser = await launch({ profile });
	const page = await open_page(browser);
	const cookie = (p) => p.cmd("Network.setCookie", { name: "auth", value: token, url: `${PAGE}/` });
	const out = [];
	try {
		await page.set_viewport({ width: 1600, height: 1000 });
		await page.cmd("Storage.clearDataForOrigin", { origin: PAGE, storageTypes: "all" });
		await cookie(page);
		let instrumented = false;

		/** **One attempt at the owner's flow.** A browser hand at the account
		 *  page (the lane's boot script writes the word), a real press on Screen,
		 *  the boot script taken away, and the tab reloaded — with everything the
		 *  page then does written to the log. */
		async function attempt(name, opts = {}) {
			console.log(`\n[pose] ── ${name} ──`);
			const said = { name };
			// a browser hand's word, written before the bundle boots. **The origin is
			// not wiped here**: the device id must stay the one the ghost row was
			// addressed to (the first attempt's clear is the run's only one).
			await cookie(page);
			const boot = await be(page, { device: SCREEN });
			await page.goto(`${PAGE}/app/auth/account`);
			await wait_for(page, `document.querySelector(".page h1")?.textContent.trim() === "Yourself"`, "the account page", 40000);
			await page.settle();
			await page.eval(`localStorage.removeItem("__pose_log"); sessionStorage.removeItem("__pose_docs")`);
			said.before = await page.eval(ROW);
			console.log("[pose] the row before the tap:", JSON.stringify(said.before));
			// a real press on Screen, the way the row asks it
			await page.click_expr(`[...document.querySelectorAll("section.strip")]
				.find((s) => s.querySelector("h2")?.textContent.trim() === "Screen")
				.querySelector(".seg button")`);
			await wait_for(page, `localStorage.getItem("talebox:pose") === "screen"`, "the kept word to be screen");
			said.kept = { row: await page.eval(ROW), page: await snapshot(page) };
			console.log("[pose] kept:", JSON.stringify(said.kept));
			// a row written *here* is the box's own latest word and still older than
			// the load below: the sharpest test of "a pre-load row is state"
			if (opts.after_tap) await opts.after_tap();

			// **The owner's reload**: the lane's boot script goes, the device stays,
			// and the tab loads with the word localStorage alone holds.
			await page.cmd("Page.removeScriptToEvaluateOnNewDocument", { identifier: boot.identifier });
			await page.eval(`localStorage.setItem("talebox:device", ${JSON.stringify(SCREEN)})`);
			if (!instrumented) {
				await page.cmd("Page.addScriptToEvaluateOnNewDocument", { source: INSTRUMENT });
				instrumented = true;
			}
			const t0 = Date.now();
			await page.goto(`${PAGE}/app/auth/account`);
			said.samples = [];
			for (const ms of [120, 300, 600, 1000, 1500, 2000, 3000, 4000]) {
				if (ms) await sleep(Math.max(0, ms - (Date.now() - t0)));
				said.samples.push({ at: Date.now() - t0, ...(await snapshot(page)) });
				if (ms === 120) writeFileSync(join(OUT, `${name}-120ms.png`), await page.screenshot());
				if (ms === 1000) writeFileSync(join(OUT, `${name}-1000ms.png`), await page.screenshot());
			}
			writeFileSync(join(OUT, `${name}-4500ms.png`), await page.screenshot());
			console.log("[pose] reload samples:", JSON.stringify(said.samples, null, "\t"));
			said.pose_frames = page.frames
				.filter((f) => f.json?.resource?.includes("pose/"))
				.map((f) => ({ at: f.at, dir: f.dir, resource: f.json.resource, value: f.json.value }));
			console.log("[pose] the page's pose row frames:", JSON.stringify(said.pose_frames));
			out.push(said);
			report.attempts[name] = said;
			return said;
		}

		const first = await attempt("first");

		// **The ghost row**: the device's own word from an earlier session, the
		// shape the owner's box held (`pose/{device}` = hand, authored by this
		// device). Written while the page is a hand and *old*, so a page that
		// reads its row as instruction flips on the reload and a page that reads
		// it as state does not.
		const GHOST = process.argv.includes("--ghost");
		const LIVE = process.argv.includes("--live");
		const WIRE = `(async () => {
			const key = Object.keys(window).find((k) => /^parcelRequire/.test(k));
			const req = window[key];
			for (const src of [...document.scripts].map((s) => s.src).filter(Boolean)) {
				const text = await (await fetch(src)).text();
				const at = text.indexOf("the wire has no box behind it");
				if (at < 0) continue;
				const ids = [...text.slice(0, at).matchAll(/[A-Za-z_$][\\w$]*\\("([^"]+)",function\\(/g)];
				for (const id of ids.reverse()) {
					try { const m = req(id[1]); if (m && typeof m.send === "function") return m } catch (e) {}
				}
			}
			return null;
		})()`;
		const write_row = (at, word) =>
			page.eval(`(async () => {
				const wire = await ${WIRE};
				if (!wire) throw new Error("no wire module on the page");
				wire.send({ resource: "pose/${SCREEN}", value: JSON.stringify({ word: ${JSON.stringify(word)}, at: ${at}, by: ${JSON.stringify(SCREEN)} }) });
				return true;
			})()`);

		if (GHOST) {
			// the hand page is still up after a fresh attempt: write the old word
			// behind its back, the way a previous session left it on the box
			await page.eval(`localStorage.setItem("talebox:pose", "screen")`);
			await write_row(Date.now() - 60_000, "hand");
			await attempt("after-ghost");
		}

		if (process.argv.includes("--ghost-late")) {
			// **the box's own latest word is the ghost**: `hand`, written after the tap
			// kept `screen` and before the page boots again — nothing on the box is
			// newer, so a page that reads a pre-boot row as *news* flips, and a page
			// that reads it as state keeps the word it booted as.
			await page.eval(`localStorage.setItem("talebox:pose", "screen")`);
			await attempt("after-ghost-late", { after_tap: () => write_row(Date.now(), "hand") });
		}

		if (LIVE) {
			// **another surface of this device** writes the word while the screen is
			// up: `at` is now, so the row is news this load has not read
			await write_row(Date.now(), "hand");
			await sleep(2500);
			report.live = { state: await snapshot(page), docs: await page.eval(`sessionStorage.getItem("__pose_docs")`) };
			console.log("[pose] after a live word:", JSON.stringify(report.live));
			writeFileSync(join(OUT, "live-2500ms.png"), await page.screenshot());
		}
		const log = await page.eval(`JSON.parse(localStorage.getItem("__pose_log") || "[]")`);
		report.logs.last = log;
		console.log(`\n[pose] the instrumented log (${log.length} rows):`);
		for (const row of log) {
			if (row.what === "setItem") console.log(`  doc${row.doc} ${row.ms}ms setItem ${row.key}=${row.value}  ${row.from}`);
			else if (row.what === "set" || row.what === "value" || row.what === "call")
				console.log(`  doc${row.doc} ${row.ms}ms ${row.what} ${row.store ?? row.fn} ${JSON.stringify(row.value ?? row.args)}  ${row.from ?? ""}`);
			else if (row.what === "frame")
				console.log(`  doc${row.doc} ${row.ms}ms frame ${JSON.stringify({ vidni: row.vidni, island: row.island, children: row.children, kept: row.kept, pose: row.pose, word: row.word })}`);
			else console.log(`  doc${row.doc} ${row.ms}ms ${row.what}`);
		}
		report.docs = await page.eval(`sessionStorage.getItem("__pose_docs")`);
		console.log(`[pose] documents in this tab: ${report.docs}`);
		writeFileSync(join(OUT, "report.json"), JSON.stringify(report, null, "\t") + "\n");
		console.log(`[pose] evidence in ${OUT}`);
	} finally {
		await page.cmd("Browser.close").catch(() => {});
		if (stack && !KEEP) {
			try {
				nu(`source scripts/source.nu\nstack down --dir '${stack.dir}'`, "stack down");
				console.log("[pose] stack down");
			} catch (e) {
				console.error(String(e));
			}
		}
	}
}

main().catch((e) => {
	console.error(e);
	process.exit(1);
});
