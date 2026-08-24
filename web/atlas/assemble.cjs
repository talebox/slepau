/**
 * The atlas assembler: route trees, per-screen fact buckets, link check,
 * markdown. Pure — everything observed comes in through the model:
 *
 *   files    Map rel -> extract.cjs result (facts, routes, defaults, news)
 *   resolve  (rel, specifier) -> rel|null      — the bundle graph's answer
 *   edges    Map rel -> Set<rel>               — sync deps, project files only
 *   islands  Map name -> root component rel    — the shell's lazy seams
 *   doors    Map app -> [{html, root}]         — each app's own html entries
 *
 * Facts are attributed to the file that holds them and bucketed per door:
 * reachable from the root alone = "always on"; from exactly one screen =
 * that screen's; from several = "shared". The link check substitutes each
 * door's real prefixes for BASE and lists what matches no known route.
 */
"use strict";

const islandPrefix = (name) => (name === "talebox" ? "/app" : `/app/${name}`);
const appOf = (rel) => (rel.match(/^apps\/([^/]+)\//) || [])[1];
const short = (rel) => rel.replace(/^apps\/[^/]+\//, "").replace(/^common\//, "@");

function assemble({ files, resolve, edges, islands, doors }) {
	const lines = [];
	const allLinks = []; // { link, app, file }
	const routeSpaces = []; // { app, bases, tree }

	const component = (rel, name) => {
		const spec = files.get(rel)?.defaults.get(name);
		return spec ? resolve(rel, spec) : null;
	};

	const hasFacts = (rel) => {
		const f = files.get(rel)?.facts;
		return f && (f.socket.length || f.http.length || f.gates.length || f.links.length);
	};

	// ---- route tree under a root component; base stays symbolic ("BASE")

	function routeTree(rootFile, base, seen = new Set()) {
		const p = files.get(rootFile);
		if (!p || seen.has(rootFile)) return [];
		seen.add(rootFile);
		const nodes = [];
		for (const r of p.routes) {
			const full = r.path ? `${base}/${r.path}`.replace(/\/+/g, "/") : base;
			const comps = r.comps.map((name) => ({ name, file: component(rootFile, name) }));
			const node = { path: full, comps, children: [] };
			for (const c of comps)
				if (c.file && files.get(c.file)?.routes.length)
					node.children = node.children.concat(routeTree(c.file, full, seen));
			nodes.push(node);
		}
		return nodes;
	}

	function collectScreens(nodes, into = new Map()) {
		for (const n of nodes) {
			for (const c of n.comps) {
				if (!c.file) continue;
				const s = into.get(c.file) ?? { name: c.name, paths: new Set() };
				s.paths.add(n.path);
				into.set(c.file, s);
			}
			collectScreens(n.children, into);
		}
		return into;
	}

	/** Transitive sync deps from `from`, not descending into other screens. */
	function closure(from, stopFiles) {
		const seen = new Set([from]);
		const stack = [from];
		while (stack.length) {
			const f = stack.pop();
			for (const dep of edges.get(f) ?? []) {
				if (seen.has(dep) || (stopFiles.has(dep) && dep !== from)) continue;
				seen.add(dep);
				stack.push(dep);
			}
		}
		return seen;
	}

	// ---- render

	function factLines(fileSet, indent) {
		for (const rel of [...fileSet].sort()) {
			if (!hasFacts(rel)) continue;
			const f = files.get(rel).facts;
			const parts = [];
			if (f.gates.length) parts.push(`gate: ${f.gates.join(", ")}`);
			if (f.socket.length)
				parts.push(`socket: ${f.socket.map((s) => `\`${s}\``).join(", ")}`);
			if (f.http.length) parts.push(`http: ${f.http.map((s) => `\`${s}\``).join(", ")}`);
			if (f.links.length)
				parts.push(`links: ${f.links.map((s) => `\`${s}\``).join(", ")}`);
			lines.push(`${indent}- ${short(rel)} — ${parts.join(" · ")}`);
		}
	}

	function renderTree(nodes, indent) {
		for (const n of nodes) {
			const comps = n.comps.map((c) => c.name).join(" + ") || "(inline)";
			lines.push(`${indent}- \`${n.path || "BASE"}\` → ${comps}`);
			renderTree(n.children, indent + "  ");
		}
	}

	function renderApp(app) {
		const island = [...islands].find(([, root]) => appOf(root) === app)?.[0];
		const roots = new Map(); // root rel -> door labels
		if (island) roots.set(islands.get(island), [`island \`${islandPrefix(island)}\``]);
		for (const d of doors.get(app) ?? []) {
			const l = roots.get(d.root) ?? [];
			l.push(`\`${d.html}\``);
			roots.set(d.root, l);
		}
		if (!roots.size) return;

		lines.push(`\n## ${app}`);

		for (const [root, doorLabels] of roots) {
			const tree = routeTree(root, "BASE");
			const screens = collectScreens(tree);
			screens.delete(root);
			const stops = new Set(screens.keys());

			lines.push(`\n### ${short(root)} — ${doorLabels.join(", ")}`);
			if (island && doorLabels[0].startsWith("island"))
				lines.push(
					`(BASE = \`${islandPrefix(island)}\` — the shell is the only member door; the old \`/${app}/app\` shape redirects here)`
				);

			if (tree.length) {
				lines.push("", "Routes:");
				renderTree(tree, "");
			}

			const always = closure(root, stops);
			const perScreen = new Map([...screens].map(([f]) => [f, closure(f, stops)]));
			const owners = new Map(); // fact file -> [screen files]
			for (const [sf, cl] of perScreen)
				for (const f of cl)
					if (!always.has(f)) owners.set(f, [...(owners.get(f) ?? []), sf]);

			const alwaysWithFacts = [...always].filter(hasFacts);
			if (alwaysWithFacts.length) {
				lines.push("", "Always on (root + everything every screen drags in):");
				factLines(alwaysWithFacts, "");
			}

			for (const [sf, s] of screens) {
				const own = [...(perScreen.get(sf) ?? [])].filter(
					(f) => owners.get(f)?.length === 1 && hasFacts(f)
				);
				if (!own.length && !hasFacts(sf)) continue;
				lines.push(
					"",
					`**${s.name}** — ${[...s.paths].map((p) => `\`${p}\``).join(", ")}`
				);
				factLines(own, "");
			}

			const shared = [...owners]
				.filter(([f, o]) => o.length > 1 && hasFacts(f))
				.map(([f]) => f);
			if (shared.length) {
				lines.push("", "Shared by several screens:");
				factLines(shared, "");
			}

			const world = new Set([
				...always,
				...[...perScreen.values()].flatMap((s) => [...s]),
			]);
			for (const f of world)
				for (const l of files.get(f).facts.links) allLinks.push({ link: l, app, file: f });
			routeSpaces.push({
				app,
				// islands keep the old `/${app}/app` base for leniency: it 302s to
				// the island, so links written in that shape still land — not dead.
				bases: island ? [islandPrefix(island), `/${app}/app`] : [`/${app}/app`],
				tree,
			});
		}
	}

	// ---- link check

	function segMatch(pat, link) {
		const ps = pat.split("/").filter(Boolean);
		const ls = link.split("/").filter(Boolean);
		const go = (i, j) => {
			if (i === ps.length) return j === ls.length;
			const p = ps[i];
			if (p.startsWith(":?")) return go(i + 1, j) || (j < ls.length && go(i + 1, j + 1));
			if (p.startsWith(":") || p === "*") return j < ls.length && go(i + 1, j + 1);
			return (
				j < ls.length && (p === ls[j] || /\{.*\}/.test(ls[j])) && go(i + 1, j + 1)
			);
		};
		return go(0, 0);
	}

	function flatPaths(nodes, out = []) {
		for (const n of nodes) {
			out.push(n.path);
			flatPaths(n.children, out);
		}
		return out;
	}

	function checkLinks() {
		const spaces = [];
		for (const { app, bases, tree } of routeSpaces)
			for (const base of bases) {
				const paths = flatPaths(tree).map((p) => p.replace(/^BASE/, base) || base);
				paths.push(base);
				spaces.push({ app, base, paths });
			}
		const known = (link) =>
			spaces.some(
				(s) =>
					(link === s.base || link.startsWith(s.base + "/")) &&
					s.paths.some((p) => segMatch(p, link))
			);

		const bad = [];
		for (const { link, app, file } of allLinks) {
			const clean = link.replace(/[?#].*$/, "");
			let miss = null;
			if (clean.startsWith("BASE")) {
				const mine = routeSpaces.filter((s) => s.app === app);
				const ok = mine.some((s) =>
					s.bases.some((b) => known(clean.replace(/^BASE/, b) || b))
				);
				if (!ok) miss = clean;
			} else if (clean.startsWith("/app")) {
				if (!known(clean)) miss = clean;
			}
			if (miss) bad.push(`- \`${miss}\` — ${appOf(file) ?? "common"}/${short(file)}`);
		}
		return [...new Set(bad)];
	}

	// ---- main

	lines.push(
		"# UI atlas",
		"",
		"What each screen shows, extracted from a dedicated Parcel build —",
		"regenerate with `atlas render` (web/atlas/). Do not edit by hand.",
		"",
		"- routes are `BASE`-relative; an island's BASE is its `/app/...` prefix",
		"  in the shell — the only member door; the old `/<app>/app` member URLs",
		"  redirect there (`@utils/base`).",
		"- `{expr}` marks a dynamic part of a resource, endpoint or link.",
		"- facts sit on the file that holds them; a screen lists only what is",
		'  reachable from it alone, the rest is under "always on" or "shared".'
	);

	const apps = [...new Set([...files.keys()].map(appOf).filter(Boolean))].sort();
	for (const app of apps) renderApp(app);

	const bad = checkLinks();
	lines.push("", "## Link check", "");
	lines.push(
		bad.length
			? "Static links that match no route this atlas knows:"
			: "Every static `/app` and BASE-relative link matches a known route."
	);
	lines.push(...bad, "");

	return {
		markdown: lines.join("\n"),
		stats: {
			apps: apps.length,
			spaces: routeSpaces.length,
			links: allLinks.length,
			unmatched: bad.length,
		},
	};
}

module.exports = { assemble, islandPrefix };
