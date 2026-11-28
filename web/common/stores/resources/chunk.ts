// Generated from the Rust resource table — do not edit.
// Regenerate (and check) with the table's own test; it rewrites
// this file and fails when it was stale, so a rename can't land
// on one side of the wire only.

/**
 * chunk's socket surface, from `slepau/chunk/src/socket.rs`'s table.
 *
 * Every name the notes app sends, and every name chunk pushes under.
 * A key is the Rust variant in snake case; a path with `{…}` segments
 * is a function of them.
 */
export const CHUNK = {
	/** Your set of notes changed — re-ask the views you are holding. Broadcast only — the node pushes this name, nobody asks for it. */
	chunks: "chunks",
	/** One note, as the editor reads it. */
	note: (id: string | number) => `chunks/${id}`,
	/** Its text: read without a value, written with one. */
	value: (id: string | number) => `chunks/${id}/value`,
	/** An edit, as a diff, to everyone still holding the old text. Broadcast only — the node pushes this name, nobody asks for it. */
	value_diff: (id: string | number) => `chunks/${id}/value/diff`,
	/** A field edit — title, body, parents, access — with the note's own block kept: the web and the app write fields, never text (`docs/notes.md`, "Writes are field-shaped"). */
	patch: (id: string | number) => `chunks/${id}/patch`,
	/** The steps back this note has. */
	history: (id: string | number) => `chunks/${id}/history`,
	/** One step back: its text, or — with a value — a restore. */
	history_step: (id: string | number, n: string | number) => `chunks/${id}/history/${n}`,
	/** **The screens that are up** (`docs/vidni.md` §7.1): the fresh `stage/{device}` rows — the hand's picker, and the only device directory there is (a row that is fresh is what makes a screen say so). */
	stages: "stage",
	/** **A screen's row: the room's state** — `{at, by, age_ms?, name?, idle, bed, show, error?}` (`docs/vidni.md` §7.1). Read without a value; written with one, and a write is an **act**: `{at, by, …only the groups it changes}` — `bed`, `show`, `idle`, `name` (plus the device's own `error`), each patched in and **stamped with the box's own clock** on arrival: the row's and a group's `at` are the box's order, a sample's `sampled_at` the device's own. A device's clock also names the body it was read from (`bed.body`, `show.body`, a guard and never a stored value): a sample about a body the row no longer holds has its clock fields left aside, because arrival is the order and the standing row is the answer. The write answers with the row that now stands, `age_ms` included. **Two of the groups are durable facts of the device** — a hand's `name` and the screen's own `idle` — so they survive a box restart and come back with the screen's first echo, while `bed`, `show`, `error` and the stamps are live (`docs/persistence.md`, "The room's durable facts"). */
	stage: (device: string | number) => `stage/${device}`,
	/** **A device's own word about its own hardware** — `{word, at, by}` (`docs/vidni.md` §1, §7.10) and **the one home of the pose**: the device is its only author (a hand cannot write *another* device's row, and the box refuses a foreign one; its own word is changed from its own settings row, `apps/auth/Account.svelte:684-718`), it reads this row, and it has no field on `stage/{device}` to answer with. Later wins by `(at, by)` on the device's own clock; this row is never the room's state. */
	pose: (device: string | number) => `pose/${device}`,
	/** Every note this user can see, newest first. */
	view_notes: "views/notes",
	/** The conflicts inbox: every copy the user can see. */
	view_conflicts: "views/conflicts",
	/** What they deleted lately, still inside the window. */
	view_trash: "views/trash",
	/** The well, from a root or from theirs. */
	view_well: (root?: string | number) => root == null ? `views/well` : `views/well/${root}`,
	/** The graph, same two shapes. */
	view_graph: (root?: string | number) => root == null ? `views/graph` : `views/graph/${root}`,
	/** **This member's own mark** — what they have read (`docs/notes.md`, "What is new for me"): their place, and one row per note they have opened, keyed by note. The member's alone: it comes off the caller's own claims and no other view reads it. **A row answers for itself**, so nothing folds this — `views/notes`, `views/well` and the rest carry their own `unread`, and home's gear clears off those. This is where a device that wrote a read elsewhere sees it land: the box pings it at the member's own devices, and the door is `GET /chunk/since`'s own truth (the place), answered live. */
	view_mark: "views/mark",
	/** This member's claims, with their note counts folded in. */
	user: "user",
	/** How far this node's pool has caught up with its DB. */
	sealed: "sealed",
	/** The stage hands a pocket what it may carry. */
	union_pickup: "union/pickup",
	/** …and hears what the pocket already holds. */
	union_offer: "union/offer",
	/** A pocket lands what it carried. */
	union_cargo: "union/cargo",
	/** The devices a peer should trust. */
	union_registers: "union/registers",
	/** …and the blobs behind them. */
	union_blobs: "union/blobs",
} as const
