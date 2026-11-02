/**
 * What the machine is allowed to say about home (docs/ui/chrome.md, "The gear
 * is the status"; docs/offline.md, "The honesty state is the machine's").
 *
 * One rule decides every branch: never promise what we can't keep.
 * - A reported drop is a fact. `socket_status$` is derived over the sockets
 *   something on the page relies on, so a reason there is real whoever holds
 *   the socket — the shell holds none of its own, its islands do. Muting on
 *   `watching_socket: false` was how a dead socket in a plain browser had no
 *   pixel anywhere (robustness 2026-09-06, WEB-1; decided §5-D6).
 * - No bridge (plain browser) -> connection state only. The guest door queues
 *   nothing, so it must not mention pending writes, sync or drains.
 * - Signed out -> actionable words, never a spinner: a stale session means
 *   home is waiting on a human, and a spinner would be a lie. In the app the
 *   journal is holding writes for that person; in a browser there is nothing
 *   to hold, so the sentence only says the one thing to do.
 *
 * Pure, so the honesty rules are testable without a DOM.
 */

import type { PendingState } from "../stores/bridge.ts"
import { saved_here } from "./offline.js"

export interface HonestyStatus {
	/** The frame's hue (`safety` on the machine); busy = work, not a colour */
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
 * @param watching_socket Does this page hold a socket, so that a quiet
 *   `socket_status$` means *connected* rather than *nothing to check*? It only
 *   decides whether silence may be called "Home ✓" (the guest door holds no
 *   socket and claims nothing). A reported drop is never muted by it.
 * @param signed_out Home refused the session mid-use (`signed_out$` from
 *   stores/user): a browser's socket learned it from a 401, the app's core
 *   says it through `pending.state` instead
 * @returns What to render, or `undefined` when there is nothing honest to say
 */
export const honesty_status = ({
	in_app = false,
	socket_status = undefined,
	pending = undefined,
	watching_socket = true,
	signed_out = false,
}: {
	in_app?: boolean
	socket_status?: string
	pending?: PendingState
	watching_socket?: boolean
	signed_out?: boolean
} = {}): HonestyStatus | undefined => {
	const count = pending?.count ?? 0

	// A stale session beats everything else: the socket can't come back and
	// every write will be refused until a person signs in, so the words are
	// the act. Warn, not bad — nothing is lost, somebody is needed.
	if (signed_out || (in_app && pending?.state === "signed_out")) {
		return {
			tone: "warn",
			label: in_app ? "Signed out — tap to sync" : "Signed out — log in again",
			detail: in_app ? waiting(count) : undefined,
			actionable: true,
			busy: false,
		}
	}

	const down = !!socket_status
	const connection: HonestyStatus = down
		? { tone: "bad", label: socket_status, actionable: false, busy: false }
		: { tone: "ok", label: "Home ✓", actionable: false, busy: false }

	// The guest door: connection state, and not a word about queues. A page
	// that holds no socket has nothing to claim while all is quiet — but a
	// drop it hears about is real, whoever's socket it was.
	if (!in_app) return down || watching_socket ? connection : undefined

	switch (pending?.state) {
		case "syncing":
			return {
				tone: "busy",
				label: count ? `Syncing ${count}…` : "Syncing…",
				actionable: false,
				busy: true,
			}
		case "offline":
			// One line, and the count inside it (`@utils/offline`): the standing
			// fact is the machine's hue, and if this ever reaches words what is
			// here is the one useful thing left to say. Saying it twice — label
			// *and* a "N waiting" detail — is the same fact in two places.
			return {
				tone: "bad",
				label: saved_here(count),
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
