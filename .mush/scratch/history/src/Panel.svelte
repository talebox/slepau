<script>
	// The panel `pages/Edit.svelte` mounts after the change: the house dialog,
	// the pointer picking the pose — and `open` the editor's own
	// `showing_history`, so a close unmounts it exactly as `{#if}` does there.
	import Modal from "@comps/Modal.svelte"
	import History from "../pages/History.svelte"
	import { is_touch$ } from "../store"

	export let id
	export let on_close = () => {}

	let open = true
	const close = () => {
		open = false
		on_close()
	}
</script>

{#if open}
	<Modal full={$is_touch$} left={!$is_touch$} on_close={close}>
		<History {id} embedded on:close={close} />
	</Modal>
{/if}
