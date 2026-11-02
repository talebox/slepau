<script>
	/**
	 * The bottom-centre dot: the old answer to "did that save?".
	 *
	 * **Behind the shell it is retired**, and it has to be, because the machine
	 * says all of it and says it better. `report()` sits inside `fetchE` and
	 * `post_progress`, so every non-quiet write in the system already turns the
	 * gear — a pitch when it lands, out of mesh when it doesn't, and it stays
	 * out until something lands. The two things this dot said that the gear
	 * doesn't both have truer homes: a dropped socket is the frame's hue
	 * (`Shell.svelte` feeds `socket_status$` to the machine's `safety` —
	 * docs/ui/chrome.md, "The gear is the status"; a signed-out session gets
	 * the shell's one act, the way back in), and "Saved"/"Upload success!" are
	 * `notifications`'. Two indicators for one fact is how they end up
	 * disagreeing.
	 *
	 * It stays for the standalone doors — samn and zarci have no shell, so no
	 * machine, so this is the only thing they have. Gated here rather than at
	 * the three call sites so there is one answer and nobody has to remember it.
	 */
	import { status } from "../stores/status";
	import { socket_status$ } from "../stores/socket";
	import { IN_SHELL } from "@utils/base";
	import Loading from "./Loading.svelte";

	let size = "15px";
	let text;
	const onBoth = (v) => {
		text = typeof v === "string" ? v : undefined;
	};
	$: $status?.then(onBoth, onBoth);
</script>

{#if !IN_SHELL}
<div class="container">
	<div class="status-container">
		{#if $socket_status$}
			<div class="status bad" style:width={size} style:height={size} />
		{:else}
			{#await $status}
				<Loading {size} />
			{:then}
				<div class="status" style:width={size} style:height={size} />
			{:catch}
				<div class="status bad" style:width={size} style:height={size} />
			{/await}
		{/if}
	</div>

	{#if $socket_status$ || text}
		<div class="text-container">{$socket_status$ || text}</div>
	{/if}
</div>
{/if}

<style>
	.status {
		background: var(--tone-ok, green);
		border-radius: 99px;
	}
	.status.bad {
		background: var(--tone-bad, red);
	}
	.container {
		position: fixed;
		bottom: 0;
		left: 50%;
		transform: translateX(-50%);
		/* The ladder's furniture (`--z-furniture`, `water.css`): the status
		   line stands over the page it belongs to, under a menu or a veil. */
		z-index: var(--z-furniture);
	}
	.text-container,
	.status-container {
		padding: 10px;
		background-color: var(--button-base);
	}
	.text-container {
		min-width: 40px;
		border-radius: 20px 20px 0 0;
	}
	.status-container {
		margin: auto;
		width: fit-content;
		border-radius: 20px 20px 0 0;
	}
</style>
