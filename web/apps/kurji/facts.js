/**
 * What the inspector says about the bytes themselves — pure shapes, kept
 * out of the component so `node --test` can hold them without a DOM.
 */
import { duration_pretty, kind_of, probe_of } from "../../common/utils/media.js"

/** `800k` for bits per second; nothing for none. */
const bits_pretty = (bits) => (bits > 0 ? `${(bits / 1000).toFixed(0)}k` : undefined)

/** `24` or `29.97` — the decimals only when they say something. */
const fps_pretty = (fps) => (fps > 0 ? fps.toFixed(2).replace(/\.00$/, "") : undefined)

/**
 * The measured facts of one record as `[label, value]` rows: what the
 * server's probe found once, so the inspector never infers it from a mime
 * type — and only the facts that exist for this kind. A document has pages
 * and no pixel size, a raw has neither, and a `null` in the list would
 * read like a bug. `bytes` is the caller's formatter (`bytes_to_pretty`).
 */
export function facts_of(media, bytes = (v) => v) {
	if (!media) return []
	const kind = kind_of(media)
	const p = probe_of(media)
	const size = p?.width > 0 && p?.height > 0 ? `${p.width} × ${p.height}` : undefined
	return [
		["kind", kind !== "unknown" ? kind : undefined],
		["size", size],
		["length", duration_pretty(p?.duration)],
		["pages", p?.pages],
		["fps", fps_pretty(p?.fps)],
		["video", p?.c_v],
		["audio", p?.c_a || (p?.has_audio ? "yes" : undefined)],
		["bitrate", bits_pretty(p?.b_v) ?? bits_pretty(p?.b_a)],
		["cover", p?.has_cover ? "yes" : undefined],
		["file", media.meta?.size > 0 ? bytes(media.meta.size) : undefined],
		["mime", media.meta?.type || undefined],
	].filter(([, v]) => v !== undefined && v !== null && v !== false && v !== "")
}

/**
 * The build pile, summed for one line: every version with its key, how
 * often the lot was served, and whether any of them failed.
 */
export function builds_of(media) {
	const list = Object.entries(media?.versions ?? {}).map(([key, v]) => ({ key, ...v }))
	return {
		list,
		hits: list.reduce((n, v) => n + (v.count ?? 0), 0),
		failed: list.some((v) => v.error),
	}
}
