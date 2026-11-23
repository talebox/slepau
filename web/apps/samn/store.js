import { SocketDB, is_ping } from "../../common/stores/socket"
import { fetchE } from "@utils/network"
import { decode } from "proquint";
import { writable } from "svelte/store"
import { fetchJson } from "../../common/utils/network"
import { setStatus } from "../../common/stores/status"
import notifications from "@stores/notifications"

export const editing_id$ = writable()

class SamnDB extends SocketDB {
	constructor() {
		super("/stream")
	}
	/**
	 * Request update for view subscribers with at least 1 listener
	 */
	maybe_request_views() {
		Object.entries(this.subs).forEach(([k, v]) => {
			if (k.startsWith("views") && v.request_on) this.maybe_request_update(k)
		})
	}
	on_message(text) {
		let m = super.on_message(text)

		// Resource changes — **a ping has no `value` at all** (`is_ping`): a
		// value of `null` is the box's answer that this node has nothing yet,
		// and re-asking it would make the answer the next question.
		if (is_ping(m)) {
			if (m.resource === "nodes") {
				this.maybe_request_views()
			} else if (m.resource.startsWith("nodes")) {
				// Request update for resource
				this.maybe_request_update(m.resource)
				// Request update for nodes
				this.maybe_request_update("views/nodes")
				// Request update for any view that includes that specific node
				Object.keys(this.subs)
					.filter(v => v.startsWith("views/") && v.includes(m.resource))
					.forEach(v => this.maybe_request_update(v))
			}
		}

		return m
	}
}

export const db = new SamnDB()

export const actions = {
	setLimb: {
		light: (node_id, limb_id, value) =>
			setStatus(fetchJson("/command", {
				body: {
					for_id: node_id,
					command: { SetLimb: [limb_id, { Actuator: { Light: value } }] },
				}
			}), { on_resolve: "Light command queued" })
	},
	toggleLimb: (node_id, limb_id) => {
		setStatus(fetchJson("/command", {
			body: {
				for_id: node_id,
				command: { ToggleLimb: limb_id },
			}
		}), { on_resolve: "Light command queued" })
	},
	setUiData: (node_id, ui_data) => {
		db.send({ resource: `edit/${node_id}`, value: JSON.stringify(ui_data) });
		// The antenna's one silent resource: `dispatch` answers `edit/<id>`
		// with `Ok(None)`, i.e. nothing at all (slepau/samn/src/socket.rs:62-76),
		// so there is no reply to wait on and no "saved" anything here could
		// honestly print. What the page does know is where the text went:
		// `send` connects before it decides, so the socket it leaves behind is
		// either open and carrying the message or still dialling with the
		// message waiting in `SocketDB.messages` (robustness 2026-09-06,
		// WEB-2: a queued write is *waiting*, not failed — and samn's service
		// is `optional` in config/routes.toml:75, so waiting is the everyday
		// case). The id keeps a burst of keystrokes to one line.
		const queued = db.socket?.readyState !== 1;
		notifications.add({
			id: "node_details",
			value: queued
				? "Name queued — waiting for the box"
				: "Name sent",
		});
	},
	/**
	 * The schedule text. Unlike `edit/<id>` this resource answers: `dispatch`
	 * returns the stored `{raw, parsed}` (slepau/samn/src/socket.rs:79-93), so
	 * the promise settles when the box has written it — the status dot can say
	 * "saved" and mean it, and a red dot means the write never landed.
	 */
	setSchedule: (value) =>
		setStatus(db.send_promise({ resource: `schedule`, value }), {
			on_resolve: "Schedule saved",
			on_reject: "Schedule not saved",
		}),
}

export const period = writable(Number(localStorage.getItem("period")) || 3600);
period.subscribe((v) => {
	localStorage.setItem("period", v)
})

const get_limit = () => window.innerWidth < 500 ? 12 : 24;
export const limit = writable(get_limit())
window.addEventListener("resize", () => limit.set(get_limit()));