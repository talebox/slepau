/**
 * The Talebox app bridge.
 *
 * The Tauri shell injects `window.__talebox__` before the SPA boots; a plain
 * browser has none. Everything here answers honestly in both worlds: with no
 * bridge nothing is ever pending, because the guest door queues nothing.
 *
 * Dependency-free on purpose (apps that also build for the browser import it),
 * and it never wires itself into `SocketDB`/`fetchE` — it only exposes the
 * seams so the shell can.
 */

import { derived, readable } from "svelte/store"
import type { Readable } from "svelte/store"

export type PendingStateKind = "ok" | "offline" | "syncing" | "signed_out"

export interface PendingState {
	/** Total queued journal entries */
	count: number
	/** Resources with >= 1 pending entry, e.g. "chunks/babab_dabab/value" */
	resources: string[]
	state: PendingStateKind
	/** Unix seconds of the last successful drain */
	synced_at?: number
}

/**
 * The family the shell is in (`core/family.rs`'s `FamilyInfo`). All four
 * fields are null/absent on a fresh install; `signed_in` is only "do we hold
 * a token", and a box is the one that answers whether it still works.
 */
export interface FamilyInfo {
	/** The root public key in hex — the canonical ID */
	root?: string | null
	/** The spoken name, `losab_badub` — a display string only */
	name?: string | null
	/** The base of the box the core is standing on (or will dial first) */
	at?: string | null
	signed_in: boolean
}

/** One row of `families()`: what a switch takes, what a person reads. */
export interface FamilyEntry {
	/** The root public key in hex — what `switch_family` hands back */
	root: string
	name: string
	active: boolean
}

export interface TaleboxBridge {
	version: 1
	/** WebSocket-shaped object over Tauri IPC, for SocketDB's make_socket */
	make_socket(url: string): WebSocket
	/** fetch-shaped transport shim */
	fetch(input: string, init?: RequestInit): Promise<Response>
	/** Current pending state, one-shot */
	pending(): Promise<PendingState>
	/** Subscribe to pending state; returns an unsubscribe fn */
	on_pending(cb: (v: PendingState) => void): () => void
	/**
	 * What build this shell is, and for which machine (a Rust triple).
	 * Optional: an older shell doesn't carry it, and the update strip
	 * simply stays quiet without it.
	 */
	app_info?(): Promise<{ version: string; target: string }>
	/** The family the shell is in, or a fresh install's empty answer. */
	family?(): Promise<FamilyInfo>
	/** Every family this install holds, display order, running one marked. */
	families?(): Promise<FamilyEntry[]>
	/** Moves to a family already held, by its root public key in hex. */
	switch_family?(root: string): Promise<FamilyInfo>
}

const KINDS = ["ok", "offline", "syncing", "signed_out"]

/** Nothing queued: the browser always, the app until the journal says otherwise */
export const pending_default = (): PendingState => ({
	count: 0,
	resources: [],
	state: "ok",
})

// `globalThis` so this also evaluates outside a browser (tests, node)
const bridge: TaleboxBridge | undefined = globalThis?.["__talebox__"]

/** Is a shell hosting us? Nothing below claims offline capability without it. */
export const in_app = !!bridge

/**
 * Trust the shape, not the sender: a partial or older bridge must not turn
 * the widget into a liar, so anything unrecognized reads as "nothing pending".
 */
export const normalize_pending = (v): PendingState => {
	const resources = Array.isArray(v?.resources)
		? v.resources.filter((r) => typeof r === "string")
		: []
	const count = Number.isFinite(v?.count)
		? Math.max(0, Math.trunc(v.count))
		: resources.length
	const state = KINDS.includes(v?.state) ? v.state : "ok"
	const r: PendingState = { count, resources, state }
	if (Number.isFinite(v?.synced_at)) r.synced_at = v.synced_at
	return r
}

/**
 * Builds a pending store over any bridge-shaped object.
 * Exported so tests (and the shell) can hand in their own, mirroring
 * `SocketDB`'s injectable `make_socket`.
 */
export const make_pending_store = (
	b?: TaleboxBridge
): Readable<PendingState> =>
	readable(pending_default(), (set) => {
		// No bridge -> a constant store; there is nobody to hear from
		if (!b) return
		let alive = true
		// One-shot first, so the widget doesn't wait for the first change
		Promise.resolve(b.pending?.()).then(
			(v) => {
				if (alive && v) set(normalize_pending(v))
			},
			() => {} // a bridge that can't answer stays at the default
		)
		const off = b.on_pending?.((v) => set(normalize_pending(v)))
		return () => {
			alive = false
			if (typeof off === "function") off()
		}
	})

export const pending$ = make_pending_store(bridge)

/**
 * Does `resource` (or anything under it) have a queued write?
 * Call sites hold ids, the journal holds full resources
 * ("chunks/babab_dabab/value"), so a prefix match is the honest answer.
 */
export const is_pending = (state: PendingState | undefined, resource: string) =>
	!!resource &&
	!!state?.resources?.some((r) => r === resource || r.startsWith(resource + "/"))

/** Store form, for `$pending_for(...)` inside components */
export const pending_for = (resource: string) =>
	derived(pending$, (p) => is_pending(p, resource))

/**
 * The shell's transports, optional by construction.
 * Feature-detect them; wiring them into `SocketDB`/`fetchE` is the app's job.
 */
export const make_socket = bridge?.make_socket?.bind(bridge)
const bridge_fetch = bridge?.fetch?.bind(bridge)
export { bridge_fetch as fetch }

/**
 * The build this shell is (`{version, target}`), or `undefined` in a
 * browser / under an older shell. The home island's update strip is the
 * consumer: it compares `version` against the node's `/release/latest`.
 */
export const app_info = (): Promise<
	{ version: string; target: string } | undefined
> =>
	bridge?.app_info
		? bridge.app_info().catch(() => undefined)
		: Promise.resolve(undefined)

/**
 * The family the shell is in, or `undefined` in a browser / older shell.
 * One read per caller at boot is enough: a switch is a full page load (the
 * identity card lands on `/app`), so nothing here has to stay live.
 */
export const family_info = (): Promise<FamilyInfo | undefined> =>
	bridge?.family ? bridge.family().catch(() => undefined) : Promise.resolve(undefined)

/**
 * Every family this install holds, display order, the running one marked.
 * Empty in a browser and under a shell older than families — which is what
 * keeps the identity card's switcher away where it means nothing.
 */
export const families = (): Promise<FamilyEntry[]> =>
	bridge?.families ? bridge.families().catch(() => []) : Promise.resolve([])

/**
 * Moves to a family this install already holds. Resolves with the booted
 * family; a refusal arrives as the core's own sentence, verbatim.
 */
export const switch_family = (root: string): Promise<FamilyInfo | undefined> =>
	bridge?.switch_family ? bridge.switch_family(root) : Promise.resolve(undefined)
