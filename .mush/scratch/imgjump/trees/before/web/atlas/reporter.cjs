/**
 * The atlas reporter: turns the finished bundle graph into docs/ui/atlas.md
 * (ATLAS_OUT overrides the destination, for `atlas check`).
 *
 * Runs inside a dedicated observation build (`node atlas/run.mjs`, config
 * `.parcelrc-atlas`) — never the dev watch. Parcel is the authority for
 * everything it is good at: which files exist in each door's world, how
 * every import resolves (aliases, extensions, index files), and which
 * dependencies are lazy (`import()` — the island seams). The *meaning* of
 * each file (routes, sockets, fetches, links) comes from extract.cjs reading
 * the original sources, because by reporter time the assets hold compiled JS.
 */
"use strict";

const { Reporter } = require("@parcel/plugin");
const fs = require("fs");
const path = require("path");
const { extractFile } = require("./extract.cjs");
const { assemble } = require("./assemble.cjs");

const WEB = path.resolve(__dirname, "..");
// The reporter is the atlas's one writer, so where it lands is its one knob:
// `atlas check` sets ATLAS_OUT and renders beside the checked-in copy to diff
// the two, instead of overwriting the file it is about to judge. A relative
// value resolves against web/ (run.mjs's cwd); unset is the checked-in path.
const OUT = path.resolve(WEB, process.env.ATLAS_OUT ?? "../docs/ui/atlas.md");

const relOf = (filePath) => path.relative(WEB, filePath).split(path.sep).join("/");
const isSource = (rel) =>
	/^(apps|common)\//.test(rel) && /\.(svelte|js|ts)$/.test(rel) && !rel.endsWith(".test.js");

module.exports = new Reporter({
	async report({ event }) {
		if (event.type !== "buildSuccess") return;
		const bg = event.bundleGraph;

		// Every asset in the graph, once.
		const assets = new Map(); // asset.id -> asset
		bg.traverse((node) => {
			if (node.type === "asset") assets.set(node.value.id, node.value);
		});

		const files = new Map(); // rel -> extract result
		const sources = new Map(); // rel -> raw code
		const edges = new Map(); // rel -> Set<rel> (sync)
		const specifiers = new Map(); // rel -> Map<specifier, rel>

		// A lazy `import()` dep resolves to a runtime shim; ask for the real
		// target behind the bundle group instead.
		const target = (dep) => {
			if (dep.priority === "lazy") {
				const r = bg.resolveAsyncDependency(dep);
				if (r?.type === "asset") return r.value;
				if (r?.type === "bundle_group")
					return assets.get(r.value.entryAssetId) ?? null;
				return null;
			}
			return bg.getResolvedAsset(dep);
		};

		// One source file can be several assets (a .svelte with a <style> is a
		// js asset and a css asset on the same path), so edges accumulate.
		for (const asset of assets.values()) {
			const rel = relOf(asset.filePath);
			if (!isSource(rel)) continue;
			if (!files.has(rel)) {
				const code = fs.readFileSync(asset.filePath, "utf8");
				sources.set(rel, code);
				files.set(rel, extractFile(rel, code));
				edges.set(rel, new Set());
				specifiers.set(rel, new Map());
			}
			for (const dep of bg.getDependencies(asset)) {
				const resolved = target(dep);
				if (!resolved) continue;
				const to = relOf(resolved.filePath);
				if (!isSource(to)) continue;
				specifiers.get(rel).set(dep.specifier, to);
				if (dep.priority === "sync") edges.get(rel).add(to);
			}
		}

		const resolve = (rel, specifier) => specifiers.get(rel)?.get(specifier) ?? null;

		// The doors: each html entry's script, and every root it `new`s up.
		const doors = new Map(); // app -> [{ html, root }]
		for (const asset of assets.values()) {
			const htmlRel = relOf(asset.filePath);
			const m = htmlRel.match(/^apps\/([^/]+)\/([^/]+\.html)$/);
			if (!m) continue;
			for (const dep of bg.getDependencies(asset)) {
				const resolved = target(dep);
				if (!resolved) continue;
				const js = relOf(resolved.filePath);
				if (!files.has(js)) continue;
				for (const name of files.get(js).news) {
					const root = resolve(js, files.get(js).defaults.get(name));
					if (!root?.endsWith(".svelte")) continue;
					const list = doors.get(m[1]) ?? [];
					if (!list.some((d) => d.html === m[2] && d.root === root))
						list.push({ html: m[2], root });
					doors.set(m[1], list);
				}
			}
		}

		// The islands, from the shell's seam file: lazy `import()`s resolved by
		// the graph; talebox's eager `{ default: Home }` via its default import.
		const islands = new Map(); // name -> root component rel
		const seamRel = "common/stores/islands.js";
		const seamSrc = sources.get(seamRel);
		if (seamSrc) {
			for (const m of seamSrc.matchAll(
				/(\w+):\s*(?:async\s*)?\(\)\s*=>\s*(?:import\(\s*["']([^"']+)["']\s*\)|\(\{\s*default:\s*(\w+)\s*\}\))/g
			)) {
				let root = null;
				if (m[2]) {
					// the seam module re-exports Index.svelte; follow one sync edge
					const seam = resolve(seamRel, m[2]);
					root = seam && [...(edges.get(seam) ?? [])][0];
				} else if (m[3]) {
					root = resolve(seamRel, files.get(seamRel).defaults.get(m[3]));
				}
				if (root) islands.set(m[1], root);
			}
		}

		const { markdown, stats } = assemble({ files, resolve, edges, islands, doors });
		fs.mkdirSync(path.dirname(OUT), { recursive: true });
		fs.writeFileSync(OUT, markdown);
		process.stdout.write(
			`atlas: ${stats.apps} apps, ${stats.spaces} route spaces, ` +
				`${stats.links} links (${stats.unmatched} unmatched) -> ${path.relative(
					path.resolve(WEB, ".."),
					OUT
				)}\n`
		);
	},
});
