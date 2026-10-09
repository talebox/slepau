/**
 * Mounts the svelte app
 */
import Preview from "./Preview.svelte"
import "./door"

new Preview({
	target: document.getElementById("app"),
	props: {}
})
