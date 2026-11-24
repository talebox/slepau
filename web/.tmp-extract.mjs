import { readFileSync } from "node:fs";

const walk = readFileSync(new URL("./e2e/pixels/vidni.mjs", import.meta.url), "utf8");

const attrs = new Set(walk.match(/data-vidni-[a-z-]+/g) ?? []);
for (const m of walk.matchAll(/dataset\.vidni([A-Za-z]+)/g)) {
	const kebab = m[1].replace(/[A-Z]/g, (c, i) => (i ? "-" : "") + c.toLowerCase());
	attrs.add("data-vidni-" + kebab);
}

const classes = new Set();
const CLS = /(?<=[\s"'`(,=:])\.([a-zA-Z][\w-]*)/g;
const lines = walk.split("\n");
const take = (text) => {
	for (const m of text.matchAll(CLS)) classes.add(m[1]);
};
const selector_line = /(\.vidni[ \[]|data-vidni)/;
for (const line of lines) if (selector_line.test(line)) take(line);
const at = lines.findIndex((l) => l.includes("data-vidni-sheet"));
if (at >= 0) for (const l of lines.slice(at, at + 20)) take(l);

console.log("ATTRS", [...attrs].sort());
console.log("CLASSES", [...classes].sort());
