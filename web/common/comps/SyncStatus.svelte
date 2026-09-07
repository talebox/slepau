<script>
	/**
	 * The offline-honesty widget in words: connection state, pending writes,
	 * sync progress.
	 *
	 * **Not in the shell.** There the machine is the only status surface
	 * (docs/ui/chrome.md, "The gear is the status"): the hue says it, and the
	 * one state that needs a person gets the shell's own act. This stays for
	 * the door that has no machine — the guest page (`talebox/home.js`) — where
	 * in the app it says what the journal holds, and in a browser, holding no
	 * socket, it says nothing at all.
	 *
	 * Layout-neutral on purpose: the embedding page places it.
	 */
	import { socket_status$ } from "../stores/socket";
	import { login } from "../utils/utils";
	import { in_app, pending$ } from "../stores/bridge";
	import { honesty_status } from "../utils/honesty";
	import Loading from "./Loading.svelte";
	import PassedSince from "./PassedSince.svelte";

	/** Does this app hold a socket at all? (the talebox landing doesn't) */
	export let watching_socket = true;
	/** What a signed-out state offers to do; a shell can pass its own flow */
	export let on_sign_in = login;

	$: status = honesty_status({
		in_app,
		socket_status: $socket_status$,
		pending: $pending$,
		watching_socket,
	});
	// Only a journal can date a drain, so only the app may date one
	$: synced_at = in_app ? $pending$?.synced_at : undefined;
</script>

{#if status}
	<svelte:element
		this={status.actionable ? "button" : "div"}
		class="sync-status fr fac"
		class:actionable={status.actionable}
		title={status.detail ?? status.label}
		on:click={() => status.actionable && on_sign_in()}
	>
		{#if status.busy}
			<Loading size="1em" />
		{:else}
			<div class="dot {status.tone}" />
		{/if}
		<span>{status.label}</span>
		{#if status.detail}
			<span class="detail">{status.detail}</span>
		{/if}
		{#if synced_at}
			<span class="detail" title="Last successful sync">
				<PassedSince epoch_seconds={synced_at} />
			</span>
		{/if}
	</svelte:element>
{/if}

<style>
	.sync-status {
		gap: 0.5em;
		margin: 0;
		padding: 0.4em 0.8em;
		font-size: 0.8rem;
		white-space: nowrap;
		border: none;
		border-radius: 20px;
		color: var(--text-main);
		background: var(--button-base);
		width: fit-content;
	}
	.actionable {
		cursor: pointer;
		outline: 2px solid var(--tone-warn, #d2b42d);
	}
	.dot {
		width: 12px;
		height: 12px;
		border-radius: 99px;
		background: var(--tone-ok, green);
		flex-shrink: 0;
	}
	.dot.warn {
		background: var(--tone-warn, #d2b42d);
	}
	.dot.bad {
		background: var(--tone-bad, red);
	}
	.detail {
		opacity: 0.7;
	}
</style>
