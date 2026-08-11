/**
 * Mounts the svelte app
 */
import Index from "./Index.svelte"

const app = new Index({
	target: document.getElementById("app")
})
