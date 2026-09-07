/**
 * Mounts the svelte app
 */
import Home from "./Home.svelte"
import "./door"



const app = new Home({
	target: document.getElementById("app")
})