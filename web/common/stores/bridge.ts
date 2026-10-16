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

/** One file read from a path the person pasted (the shell's own door). */
export interface PathRead {
	/** The file's own basename, for the record's name. */
	name: string
	/** The mime the shell guessed from the extension, or application/octet-stream. */
	type: string
	/** Byte length. */
	size: number
	/** The bytes, base64 (Tauri IPC carries JSON). */
	bytes: string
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
	 * The shell resumed the page after freezing it (Android's onResume,
	 * `app/src-tauri/src/lib.rs` → `talebox://resumed`). An edge, not a value:
	 * there is no one-shot reading of it the way `pending()` reads the queue.
	 */
	on_resume(cb: () => void): () => void
	/**
	 * What build this shell is, and for which machine (a Rust triple).
	 * Optional: a host that doesn't carry it leaves the update strip quiet.
	 */
	app_info?(): Promise<{ version: string; target: string }>
	/** The family the shell is in, or a fresh install's empty answer. */
	family?(): Promise<FamilyInfo>
	/** Every family this install holds, display order, running one marked. */
	families?(): Promise<FamilyEntry[]>
	/** Moves to a family already held, by its root public key in hex. */
	switch_family?(root: string): Promise<FamilyInfo>
	/** Reads one path the person pasted — a `text/uri-list` entry or a plain
	 *  absolute path. The shell alone has this; a browser page does not. */
	read_path?(path: string): Promise<PathRead>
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
 * Trust the shape, not the sender: a partial bridge must not turn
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
 * The shell's "the page came back" edge, as `on_resume` sees it. A host that
 * never carries it — a plain browser — subscribes to nothing, the same way it
 * has nothing pending.
 *
 * A carried socket never sees its own wire die (`SocketDB.carried`), so this
 * is how an app store tells it the page is back and it should ask its open
 * reads again (`SocketDB.refresh`) — the reconnect a real socket would have
 * had and a carried one never gets. Exported so tests (and the shell) can
 * hand in their own, mirroring `make_pending_store`.
 */
export const make_resume_listener =
	(b?: TaleboxBridge) =>
	(cb: () => void): (() => void) =>
		b?.on_resume ? b.on_resume(cb) : () => {}

/** The shell's resume edge, or a no-op where no shell is hosting us */
export const on_resume = make_resume_listener(bridge)

/**
 * **The shell's wire came back** — the edge `on_resume` is not.
 *
 * `on_resume` says the *page* is back. It does not say the core has a wire:
 * the shell resumes the webview and, in the same breath, pokes a wire a
 * freeze left silent and dials again (`app/src-tauri/src/lib.rs`'s mobile
 * `WindowEvent::Resumed` → `Handle::poke`, `client/src/conn/dial.rs`). So the
 * resume edge fires **while the core is still making the connection**, and a
 * read that races the dial is answered `Offline` there and then — which
 * `app/src-tauri/src/commands.rs::read` reads as "the box couldn't be asked"
 * and answers from the core's last-known view of that resource. A carried
 * socket that asked only on resume therefore re-holds the very view it held
 * before the freeze — a turn frozen mid-answer — and **never asks again**:
 * the turn it was waiting on is over (no more pings), and a carried socket
 * never sees a reconnect (`SocketDB.carried`). That is a chat that only a
 * restart renders, and it is why the resume edge is not enough on its own.
 *
 * This is the reconnect, as the page can hear it: the wire's own state, which
 * the core already reports for the honesty widget (`Live::kind` →
 * `ok`/`syncing`/`offline`/`signed_out`, `EV_PENDING`). The edge fires when
 * the state **leaves `offline`** — the phase that covers both "dialing" and
 * "nothing to dial", and the one every read answered from the cache belongs
 * to. It does not fire on the queue's own `syncing` → `ok`: a drain is not a
 * reconnect.
 *
 * Exported so tests (and the shell) can hand in their own bridge, mirroring
 * `make_pending_store`/`make_resume_listener`.
 */
export const make_wire_back_listener =
	(b?: TaleboxBridge) =>
	(cb: () => void): (() => void) => {
		if (!b?.on_pending) return () => {}
		let alive = true
		let last: PendingStateKind | undefined
		// An event is its own word; the one-shot is only a seed, and a seed
		// that arrived after the first event must not overwrite it.
		let seen = false
		// The one-shot first, so a listener wired while the wire is already
		// down knows what it is coming back *from* — a transition needs both
		// ends, and the end before the first event is the shell's to say.
		Promise.resolve(b.pending?.()).then(
			(v) => {
				if (alive && !seen && v) last = normalize_pending(v).state
			},
			() => {} // a bridge that can't answer leaves nothing to compare
		)
		const off = b.on_pending?.((v) => {
			const state = normalize_pending(v).state
			// Both ends reachable: leaving `offline` for a wire, never for a
			// signed-out session (there is nothing to ask then).
			const back = last === "offline" && (state === "ok" || state === "syncing")
			seen = true
			last = state
			if (back && alive) cb()
		})
		return () => {
			alive = false
			if (typeof off === "function") off()
		}
	}

/** The shell's wire-back edge, or a no-op where no shell is hosting us */
export const on_wire_back = make_wire_back_listener(bridge)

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
 * The build this shell is (`{version, target}`), or `undefined` where no
 * shell is hosting us. The home island's update strip is the
 * consumer: it compares `version` against the node's `/release/latest`.
 */
export const app_info = (): Promise<
	{ version: string; target: string } | undefined
> =>
	bridge?.app_info
		? bridge.app_info().catch(() => undefined)
		: Promise.resolve(undefined)

/**
 * The family the shell is in, or `undefined` where no shell is hosting us.
 * One read per caller at boot is enough: a switch is a full page load (the
 * account page's list lands on `/app`), so nothing here has to stay live.
 */
export const family_info = (): Promise<FamilyInfo | undefined> =>
	bridge?.family ? bridge.family().catch(() => undefined) : Promise.resolve(undefined)

/**
 * Every family this install holds, display order, the running one marked.
 * Empty where no shell is hosting us — which is what keeps the account
 * page's switcher away where it means nothing.
 */
export const families = (): Promise<FamilyEntry[]> =>
	bridge?.families ? bridge.families().catch(() => []) : Promise.resolve([])

/**
 * Moves to a family this install already holds. Resolves with the booted
 * family; a refusal arrives as the core's own sentence, verbatim.
 */
export const switch_family = (root: string): Promise<FamilyInfo | undefined> =>
	bridge?.switch_family ? bridge.switch_family(root) : Promise.resolve(undefined)

/** What came back, cut short enough to put in a notice. */
const seen = (v: unknown) => {
	try {
		return (JSON.stringify(v) ?? String(v)).slice(0, 200)
	} catch {
		return String(v)
	}
}

/**
 * The `PathRead` as the `File` the shared upload door takes
 * (`common/stores/media.ts`'s `post_many`). Base64 → bytes here, once —
 * the door wants a `File` and never a base64 string.
 *
 * The house trusts the shape, not the sender: a payload that is not the
 * documented one is refused with a sentence naming what actually came back,
 * never dressed up as a `File` whose name is `undefined`.
 */
export const file_of = (read: PathRead): File => {
	if (
		!read ||
		typeof read.name !== "string" ||
		!read.name ||
		typeof read.bytes !== "string"
	)
		throw new Error(`a path read came back as no file: ${seen(read)}`)
	let binary: string
	try {
		binary = atob(read.bytes)
	} catch {
		throw new Error(`a path read came back as base64 the page can't decode: ${seen(read)}`)
	}
	const bytes = new Uint8Array(binary.length)
	for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
	return new File([bytes], read.name, {
		type: typeof read.type === "string" && read.type ? read.type : "application/octet-stream",
	})
}

/**
 * A path reader over any bridge-shaped object (the house's injectable seam,
 * like `make_pending_store`/`make_resume_listener`). A host with no
 * `read_path` at all — a browser — refuses in a sentence: nothing here ever
 * resolves a file nobody read.
 */
export const make_path_reader =
	(b?: TaleboxBridge) =>
	(path: string): Promise<File> => {
		if (!b?.read_path)
			return Promise.reject(
				new Error(
					"no shell is hosting this page, so nothing here can read a path on this machine — use the attach button"
				)
			)
		// The shell's own refusal is its sentence, verbatim: it is not ours to rewrite
		return b.read_path(path).then(file_of)
	}

/**
 * The shell's read-a-path door, or `undefined` where no shell is hosting us:
 * a browser page has no such power — reading a path on this machine is the
 * shell's, running as the person — so a caller tells them apart with
 * `if (read_path)`. Never a stub that resolves nothing.
 */
export const read_path: ((path: string) => Promise<File>) | undefined = bridge?.read_path
	? make_path_reader(bridge)
	: undefined
