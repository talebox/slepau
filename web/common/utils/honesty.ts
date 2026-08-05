/**
 * What the offline-honesty widget is allowed to say.
 *
 * One rule decides every branch: never promise what we can't keep.
 * - No bridge (plain browser) -> connection state only. The guest door queues
 *   nothing, so it must not mention pending writes, sync or drains.
 * - "signed_out" -> actionable words, never a spinner: a stale token means the
 *   drain is waiting on a human, and a spinner would be a lie.
 *
 * Pure, so the honesty rules are testable without a DOM.
 */

import type { PendingState } from "../stores/bridge.ts"

export interface HonestyStatus {
	/** Dot colour, in Status.svelte's language (busy = spinner instead) */
	tone: "ok" | "warn" | "bad" | "busy"
	label: string
	/** Second line, only when it adds information */
	detail?: string
	/** The user can fix it -> render something clickable, not a spinner */
	actionable: boolean
	/** Work is genuinely happening right now */
	busy: boolean
}

const waiting = (count: number) =>
	count ? `${count} waiting` : undefined

/**
 * @param in_app Is a shell hosting us? (`in_app` from stores/bridge)
 * @param socket_status `socket_status$`: undefined = connected, else the reason
 * @param pending The bridge's pending state, ignored entirely without a shell
 * @param watching_socket Does this app hold a socket at all? (talebox home doesn't)
 * @returns What to render, or `undefined` when there is nothing honest to say
 */
export const honesty_status = ({
	in_app = false,
	socket_status = undefined,
	pending = undefined,
	watching_socket = true,
}: {
	in_app?: boolean
	socket_status?: string
	pending?: PendingState
	watching_socket?: boolean
} = {}): HonestyStatus | undefined => {
	const down = watching_socket && !!socket_status
	const connection: HonestyStatus = down
		? { tone: "bad", label: socket_status, actionable: false, busy: false }
		: { tone: "ok", label: "Home ✓", actionable: false, busy: false }

	// The guest door: connection state, and not a word about queues
	if (!in_app) return watching_socket ? connection : undefined

	const count = pending?.count ?? 0
	switch (pending?.state) {
		case "signed_out":
			return {
				tone: "warn",
				label: "Signed out — tap to sync",
				detail: waiting(count),
				actionable: true,
				busy: false,
			}
		case "syncing":
			return {
				tone: "busy",
				label: count ? `Syncing ${count}…` : "Syncing…",
				actionable: false,
				busy: true,
			}
		case "offline":
			return {
				tone: "bad",
				label: "Offline — saved here",
				detail: waiting(count),
				actionable: false,
				busy: false,
			}
		default:
			// Connected and drained, unless the socket says otherwise
			if (count) {
				return {
					tone: "warn",
					label: `${count} to send`,
					actionable: false,
					busy: false,
				}
			}
			return connection
	}
}
