/** compare — the before table (`frames.json`, today's `reserve_style`) against
 *  the after table (`fix-frames.json`, the fitted rule), per scenario: which
 *  frames did not wear the box the bytes settled into. Writes `fix.md`. */
import { readFileSync, writeFileSync } from "node:fs"

const HERE = new URL(".", import.meta.url).pathname
const before = JSON.parse(readFileSync(HERE + "frames.json", "utf8"))
const after = JSON.parse(readFileSync(HERE + "fix-frames.json", "utf8"))
const by_id = Object.fromEntries(after.map((s) => [s.id, s]))

/** The box the bytes fit into: the last frame of the **fixed** run (there the
 *  reservation is the fitted box and is dropped or correct). */
const settled = (sc) => {
	const r = [...sc.frames].reverse().find((f) => f.nat_w > 0 && f.nat_h > 0)
	return r ? { w: r.w, h: r.h, nat: `${r.nat_w}x${r.nat_h}` } : null
}
/** Every frame whose box does not equal the fitted box (2% slack, like the
 *  report). A frame with no tile drawn is no box. */
const wrong = (sc, ref) => {
	if (!ref) return []
	return sc.frames
		.filter((f) => f.w > 0 && (Math.abs(f.w - ref.w) > 0.02 * ref.w || Math.abs(f.h - ref.h) > 0.02 * ref.h))
		.map((f) => f.frame)
}
const f00 = (sc) => {
	const r = sc.frames.find((f) => f.w > 0)
	return r ? `${r.w.toFixed(1)}×${r.h.toFixed(1)} nat=${r.nat_w}×${r.nat_h}` : "—"
}

let md = `# picbox — the fix, before and after

The same rig as \`report.md\` (\`probe.mjs\` over CDP, \`file://\`, bytes held by
\`Fetch.requestPaused\`), re-run with the **fixed reservation**
(\`lib/sizes.js::reserve_style(size, cap)\`, the tile's cap \`22rem\` carried back
through the ratio). Frames: \`fix-frames/<scenario>/f00…f13.png\`.

- **before** = \`width: <w>px; aspect-ratio: auto <w> / <h>\` (today).
- **after** = \`width: min(<w>px, calc(22rem * <w> / <h>)); aspect-ratio: auto <w> / <h>\`.

\`f00\` is the tile's very first paint (the bytes still 0×0); \`settled\` is the
box the bytes fit into. \`wrong frames\` lists every frame that did not already
wear the settled box — the flash.

| scenario | f00 before | f00 after | settled | wrong before | wrong after |
|---|---|---|---|---|---|
`
for (const sc of before) {
	const a = by_id[sc.id]
	const s = settled(a)
	md += `| ${sc.id} | ${f00(sc)} | ${f00(a)} | ${s ? `${s.w.toFixed(1)}×${s.h.toFixed(1)} nat=${s.nat}` : "—"} | ${wrong(sc, s).join(", ") || "—"} | ${wrong(a, s).join(", ") || "—"} |\n`
}
writeFileSync(HERE + "fix.md", md)
console.log("wrote fix.md")
