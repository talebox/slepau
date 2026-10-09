/**
 * Svelte action: grow a textarea with its content up to a max height.
 * Resizes on mount (prefilled edit boxes) and on every input event; callers
 * that clear the value programmatically (no input event fires) reset
 * `style.height` themselves.
 */
export function autogrow(node, max = 192) {
	const resize = () => {
		node.style.height = "auto"
		node.style.height = Math.min(node.scrollHeight, max) + "px"
	}
	node.addEventListener("input", resize)
	if (node.value) resize()
	return { destroy: () => node.removeEventListener("input", resize) }
}
