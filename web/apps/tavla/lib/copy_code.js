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
		// A refused clipboard is said, never swallowed: the mark turns to ✗ and
		// the title says what to do instead, for as long as the ✓ would have
		// stood. (The message's own Copy says the same sentence in words — a
		// red mark and its sentence, `MsgMenu.svelte`'s `RefusalMark` — because
		// there the act has room for them.)
		try {
			await navigator.clipboard.writeText(pre.textContent || "")
			flash(btn, "✓", "Copy code")
		} catch {
			flash(btn, "✗", "Couldn't copy — select the code and copy it by hand")
		}
	})
	return btn
}

/** The mark the button wears for a moment, with the title that goes with it. */
function flash(btn, mark, title) {
	btn.textContent = mark
	btn.title = title
	setTimeout(() => {
		btn.textContent = "⧉"
		btn.title = "Copy code"
	}, 1200)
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
