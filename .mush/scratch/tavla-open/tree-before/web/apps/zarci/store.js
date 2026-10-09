import { SocketDB } from "@stores/socket"
import { setStatus } from "@stores/status"
import media from "@stores/media"
import { writable } from "svelte/store"

// class ZarciDB extends SocketDB {
// 	constructor() {
// 		super("/zarci/stream")
// 	}
// }

// export const db = new ZarciDB()

export const cart = (() => {
	let { set, update, subscribe } = writable({ "nrf24": 1 });
	return {
		set, update, subscribe, add: (id, amount) => update(v => {
			// Modify or insert
			if (!v[id]) v[id] = amount; else v[id] += amount;
			return { ...v }
		})
	}
})()