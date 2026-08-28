/**
 * Svelte action: attach a hover-revealed copy button to every <pre> block
 * inside a message bubble. Like export_images, re-runs after {@html}
 * re-renders (MutationObserver).
 */

function make_button(pre) {
	const btn = document.createElement("button")
	btn.className = "code-copy"
	btn.type = "button"
	btn.title = "Copy code"
	btn.textContent = "⧉"
	btn.addEventListener("click", async (e) => {
		e.preventDefault()
		e.stopPropagation()
		try {
			await navigator.clipboard.writeText(pre.textContent || "")
			btn.textContent = "✓"
			setTimeout(() => (btn.textContent = "⧉"), 1200)
		} catch {}
	})
	return btn
}

function wrap(pre) {
	if (!pre.isConnected || !pre.parentElement) return
	const wrapper = document.createElement("div")
	wrapper.className = "code-wrap"
	pre.parentElement.insertBefore(wrapper, pre)
	wrapper.appendChild(pre)
	wrapper.appendChild(make_button(pre))
}

function process(node) {
	node.querySelectorAll("pre:not([data-copy])").forEach((pre) => {
		pre.dataset.copy = "1"
		wrap(pre)
	})
}

export function copy_code(node) {
	const run = () => process(node)
	run()
	const observer = new MutationObserver(run)
	observer.observe(node, { childList: true, subtree: true })
	return { destroy: () => observer.disconnect() }
}
