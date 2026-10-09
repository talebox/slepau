/**
 * Per-file fact extraction for the atlas (reporter.cjs assembles the whole).
 *
 * `.svelte` files go through `svelte/compiler`'s real parser: template nodes
 * give us `<Route>`/`<Gate>`/`href`, and the scripts' ESTree gives us
 * `subscribeTo`/`fetchE`/`fetch`/`app_href`/`navigate`/`at` — comments, doc
 * examples and commented-out routes simply aren't in the tree. Plain `.js`/`.ts` use
 * a comment-stripped regex pass instead (acorn can't parse TS, and the
 * fact-bearing js files are flat call tables), and it doubles as the
 * fallback for a .svelte the compiler rejects.
 *
 * Dynamic strings become patterns: `chunks/${id}` reads `chunks/{id}` — unless
 * the expression is a bare identifier bound top-level to a string literal
 * (`const API = "/vreji"`), which substitutes in place.
 */
"use strict";

let compiler;
const sv = () => (compiler ??= require("svelte/compiler"));

const clip = (s) => (s.length <= 28 ? s : "…");
const norm = (s, consts) =>
	s.replace(/\$\{([^}]*)\}/g, (_, e) => {
		const id = e.trim();
		return consts?.get(id) ?? `{${clip(id)}}`;
	});

function blank(rel) {
	return {
		rel,
		facts: { socket: [], http: [], gates: [], links: [] },
		routes: [], // { path, comps: [local names] }
		hasRouter: false,
		defaults: new Map(), // local default-import name -> specifier
		news: [], // `new X(...)` local names (door roots in entry js)
		consts: new Map(), // top-level NAME -> string literal, for substitution
	};
}

// ------------------------------------------------------------ AST helpers

/** Generic walk over anything with a `.type` — svelte template + ESTree. */
function walk(node, cb) {
	if (!node || typeof node !== "object") return;
	if (Array.isArray(node)) {
		for (const n of node) walk(n, cb);
		return;
	}
	if (node.type) cb(node);
	for (const k in node) if (k !== "parent") walk(node[k], cb);
}

const exprTag = (node, code, consts) =>
	(node.type === "Identifier" ? consts?.get(node.name) : null) ??
	`{${clip(code.slice(node.start, node.end).trim())}}`;

/** A string-ish expression as a pattern, or null if it isn't one. */
function strOf(node, code, consts) {
	if (!node) return null;
	if (node.type === "Literal" && typeof node.value === "string") return node.value;
	if (node.type === "TemplateLiteral") {
		let s = "";
		node.quasis.forEach((q, i) => {
			s += q.value.cooked ?? q.value.raw;
			if (i < node.expressions.length)
				s += exprTag(node.expressions[i], code, consts);
		});
		return s;
	}
	if (node.type === "BinaryExpression" && node.operator === "+") {
		const l = strOf(node.left, code, consts);
		const r = strOf(node.right, code, consts);
		if (l !== null || r !== null)
			return (
				(l ?? exprTag(node.left, code, consts)) + (r ?? exprTag(node.right, code, consts))
			);
	}
	return null;
}

const attr = (n, name) =>
	n.attributes?.find((a) => a.type === "Attribute" && a.name === name);
const mustache = (a) =>
	a && Array.isArray(a.value) && a.value.length === 1 && a.value[0].type === "MustacheTag"
		? a.value[0].expression
		: null;

/** An attribute's value as a pattern; null when absent or fully opaque. */
function attrString(a, code, consts) {
	if (!a || a.value === true || !Array.isArray(a.value)) return null;
	const s = a.value
		.map((v) =>
			v.type === "Text" ? v.data
			: v.type === "MustacheTag" ?
				strOf(v.expression, code, consts) ?? exprTag(v.expression, code, consts)
			: ""
		)
		.join("");
	// A lone `{expr}` says nothing — and `href={at("/x")}` is already caught
	// as an `at()` call by the expression walk.
	return !s || /^\{[^{}]*\}$/.test(s) ? null : s;
}

function astFacts(ast, code, out) {
	const consts = out.consts;
	walk(ast, (n) => {
		if (n.type === "CallExpression") {
			const c = n.callee;
			const name =
				c.type === "Identifier" ? c.name
				: c.type === "MemberExpression" && !c.computed ? c.property.name
				: null;
			const arg = (i) => strOf(n.arguments?.[i], code, consts);
			if (name === "subscribeTo") {
				const s = arg(0);
				if (s) out.facts.socket.push(s);
			} else if (
				name === "fetchE" ||
				name === "fetchJson" ||
				name === "post_progress" ||
				name === "fetch"
			) {
				// raw fetch too; a non-string-ish first arg (`fetch(event.request)`)
				// makes arg(0) null and the call is skipped.
				const s = arg(0);
				if (s) {
					// `post_progress` is a body-carrying write by construction
					// (an upload — xhr so it can report progress).
					let method = name === "fetchJson" || name === "post_progress" ? "POST" : "GET";
					const opts = n.arguments[1];
					if (opts?.type === "ObjectExpression")
						for (const p of opts.properties)
							if (p.key?.name === "method" && p.value?.type === "Literal")
								method = p.value.value;
					out.facts.http.push(`${method} ${s}`);
				}
			} else if (name === "app_href") {
				const app = n.arguments?.[0]?.type === "Literal" ? n.arguments[0].value : null;
				if (app) {
					const p = arg(1) ?? "";
					const prefix = app === "talebox" ? "/app" : `/app/${app}`;
					out.facts.links.push(
						p.startsWith("/app") ? prefix + p.slice(4) : `/${app}${p}`
					);
				}
			} else if (name === "at") {
				const s = arg(0);
				if (s !== null) out.facts.links.push("BASE" + s);
			} else if (name === "navigate") {
				const s = arg(0);
				if (s) out.facts.links.push(s);
			}
		}
		if (n.type === "InlineComponent" && n.name === "Gate") {
			const e = mustache(attr(n, "assert"));
			if (e?.type === "Identifier")
				out.facts.gates.push(e.name.replace(/^user_assert_/, ""));
		}
		if (n.type === "InlineComponent" && n.name === "Link") {
			const s = attrString(attr(n, "to"), code, consts);
			if (s) out.facts.links.push(s);
		}
		if (n.type === "Element" || n.type === "InlineComponent") {
			const s = attrString(attr(n, "href"), code, consts);
			if (s) out.facts.links.push(s);
		}
	});
}

/** Top-level `const/let NAME = "literal"` in either script — fed to strOf/norm. */
function astConsts(ast, out) {
	for (const part of [ast.instance, ast.module])
		for (const n of part?.content?.body ?? []) {
			const v = n.type === "ExportNamedDeclaration" ? n.declaration : n;
			if (v?.type !== "VariableDeclaration") continue;
			for (const d of v.declarations)
				if (
					d.id.type === "Identifier" &&
					d.init?.type === "Literal" &&
					typeof d.init.value === "string"
				)
					out.consts.set(d.id.name, d.init.value);
		}
}

function astRoutes(ast, code, out) {
	walk(ast.html, (n) => {
		if (n.type !== "InlineComponent") return;
		if (n.name === "Router") out.hasRouter = true;
		if (n.name !== "Route") return;
		const p = attrString(attr(n, "path"), code, out.consts) ?? "";
		const comps = [];
		const c = mustache(attr(n, "component"));
		if (c?.type === "Identifier") comps.push(c.name);
		else
			walk(n.children ?? [], (m) => {
				if (
					m.type === "InlineComponent" &&
					/^[A-Z]/.test(m.name) &&
					m.name !== "Route" &&
					m.name !== "Router" &&
					!comps.includes(m.name)
				)
					comps.push(m.name);
			});
		out.routes.push({ path: p, comps });
	});
}

function astImports(ast, out) {
	for (const part of [ast.instance, ast.module]) {
		if (!part) continue;
		walk(part.content, (n) => {
			if (n.type === "ImportDeclaration")
				for (const s of n.specifiers)
					if (s.type === "ImportDefaultSpecifier")
						out.defaults.set(s.local.name, n.source.value);
		});
	}
}

// ------------------------------------------------------- regex fallback

const STR_AT = (n) => `(["'\`])((?:\\\\.|(?!\\${n}).)*?)\\${n}`;
const STR = STR_AT(1);

/** Comments out before any fact is read; `//` only when whitespace-led. */
const strip = (text) =>
	text
		.replace(/<!--[\s\S]*?-->/g, "")
		.replace(/\/\*[\s\S]*?\*\//g, "")
		.replace(/(^|[ \t])\/\/.*$/gm, "$1");

/** The argument list of the call whose `(` sits at `i` — a balance scan. */
function callSlice(text, i) {
	let d = 0;
	for (let j = i; j < text.length && j < i + 900; j++) {
		if (text[j] === "(") d++;
		else if (text[j] === ")" && !--d) return text.slice(i, j);
	}
	return text.slice(i, i + 400);
}

function regexExtract(raw, out) {
	const text = strip(raw);

	// column-0 declarations are top-level here (nested code is tab-indented)
	for (const m of text.matchAll(
		/^(?:export\s+)?(?:const|let)\s+([A-Za-z_$][\w$]*)\s*=\s*(["'])((?:\\.|(?!\2).)*?)\2/gm
	))
		out.consts.set(m[1], m[3]);

	for (const m of text.matchAll(/import\s+([A-Za-z_$][\w$]*)\s+from\s*["']([^"']+)["']/g))
		out.defaults.set(m[1], m[2]);
	for (const m of text.matchAll(/\bnew\s+([A-Za-z_$][\w$]*)\s*\(/g))
		if (!out.news.includes(m[1])) out.news.push(m[1]);

	for (const m of text.matchAll(new RegExp(String.raw`\bsubscribeTo\(\s*` + STR, "g"))) {
		let res = norm(m[2], out.consts);
		if (/^\s*\+/.test(text.slice(m.index + m[0].length))) res += "{…}";
		out.facts.socket.push(res);
	}
	// raw fetch included; the string-first-arg requirement skips fetch(req, …)
	for (const m of text.matchAll(
		new RegExp(String.raw`\b(fetchE|fetchJson|post_progress|fetch)\(\s*` + STR_AT(2), "g")
	)) {
		const call = callSlice(text, m.index + m[1].length);
		const method =
			call.match(/method:\s*["'](\w+)["']/)?.[1] ??
			(m[1] === "fetchJson" || m[1] === "post_progress" ? "POST" : "GET");
		out.facts.http.push(`${method} ${norm(m[3], out.consts)}`);
	}
	for (const m of text.matchAll(/<Gate\b[^>]*?assert=\{\s*([\w$.]+)/gs))
		out.facts.gates.push(m[1].replace(/^user_assert_/, ""));
	for (const m of text.matchAll(/href=\s*"([^"{][^"]*)"/g)) out.facts.links.push(m[1]);
	for (const m of text.matchAll(
		new RegExp(String.raw`\bapp_href\(\s*["'](\w+)["']\s*(?:,\s*` + STR_AT(2) + `)?`, "g")
	)) {
		const p = norm(m[3] ?? "", out.consts);
		const prefix = m[1] === "talebox" ? "/app" : `/app/${m[1]}`;
		out.facts.links.push(p.startsWith("/app") ? prefix + p.slice(4) : `/${m[1]}${p}`);
	}
	for (const m of text.matchAll(new RegExp(String.raw`[^\w.$]at\(\s*` + STR, "g")))
		out.facts.links.push("BASE" + norm(m[2], out.consts));
	for (const m of text.matchAll(new RegExp(String.raw`\bnavigate\(\s*` + STR, "g")))
		out.facts.links.push(norm(m[2], out.consts));
	for (const m of text.matchAll(/<Link\b[^>]*?\bto="([^"]*)"/gs))
		out.facts.links.push(m[1]);
	for (const m of text.matchAll(new RegExp(String.raw`\bto=\{at\(\s*` + STR, "gs")))
		out.facts.links.push("BASE" + norm(m[2], out.consts));

	out.hasRouter = /<Router\b/.test(text);
	for (const m of text.matchAll(/<Route\b((?:[^>"']|"[^"]*"|'[^']*')*?)(\/?)>/gs)) {
		const attrs = m[1];
		const p = attrs.match(/path="([^"]*)"/)?.[1] ?? "";
		const comps = [];
		const c = attrs.match(/component=\{([\w$]+)\}/);
		if (c) comps.push(c[1]);
		else if (m[2] !== "/") {
			const end = text.indexOf("</Route>", m.index);
			const slot = end < 0 ? "" : text.slice(m.index + m[0].length, end);
			for (const t of slot.matchAll(/<([A-Z][\w]*)/g))
				if (!comps.includes(t[1])) comps.push(t[1]);
		}
		out.routes.push({ path: p, comps });
	}
}

// ------------------------------------------------------------------ api

function extractFile(rel, code) {
	const out = blank(rel);
	if (rel.endsWith(".svelte")) {
		try {
			const ast = sv().parse(code);
			astConsts(ast, out);
			astFacts(ast, code, out);
			astRoutes(ast, code, out);
			astImports(ast, out);
			finish(out);
			return out;
		} catch {
			// a script the svelte parser can't take (lang="ts"): regex it is
		}
	}
	regexExtract(code, out);
	finish(out);
	return out;
}

function finish(out) {
	for (const k of Object.keys(out.facts)) out.facts[k] = [...new Set(out.facts[k])];
}

module.exports = { extractFile };
