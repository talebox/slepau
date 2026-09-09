<script>
	import { onDestroy } from "svelte";
	import Takeover from "./Takeover.svelte";

	let modal;
	export let on_close;

	const handle_keydown = (e) => {
		if (e.key === "Escape") {
			on_close?.();
			return;
		}

		if (e.key === "Tab") {
			// trap focus
			const nodes = modal.querySelectorAll("*");
			const tabbable = Array.from(nodes).filter((n) => n.tabIndex >= 0);

			let index = tabbable.indexOf(document.activeElement);
			if (index === -1 && e.shiftKey) index = 0;

			index += tabbable.length + (e.shiftKey ? -1 : 1);
			index %= tabbable.length;

			tabbable[index].focus();
			e.preventDefault();
		}
	};

	const previously_focused =
		typeof document !== "undefined" && document.activeElement;

	if (previously_focused) {
		onDestroy(() => {
			previously_focused.focus();
		});
	}
</script>

<svelte:window on:keydown={handle_keydown} />

<!-- `aria-modal` means nothing else on screen is available, and the machine is
     on screen — so it leaves the top corner for a berth while this is up
     (docs/ui/chrome.md). The house default for now; a dialog is centered, so
     any border is bare and there is nothing here that knows better. This is
     also every `Confirm`, which wraps this. -->
<Takeover />

<div class="modal-background" on:click={() => on_close?.()} />

<div class="modal" role="dialog" aria-modal="true" bind:this={modal}>
	<slot />
</div>

<style>
	.modal-background {
		position: fixed;
		top: 0;
		left: 0;
		width: 100%;
		height: 100%;
		background: rgba(0, 0, 0, 0.3);
	}

	/* `fixed`, not `absolute`: a dialog is centred on the *screen*, and an
	   absolute one with no positioned ancestor hangs off the top of the
	   document instead — invisible above the fold on any page you had to
	   scroll to reach. This is every `Confirm` too. */
	.modal {
		position: fixed;
		left: 50%;
		top: 50%;
		width: calc(100vw - 4em);
		max-width: 32em;
		max-height: calc(100vh - 4em);
		overflow: auto;
		transform: translate(-50%, -50%);
		padding: 2em;
		border-radius: 2em;
		outline: 2px solid var(--border);
		background: var(--background-alt);
	}
</style>
