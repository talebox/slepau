<script>
	/**
	 * The answer and its refusal — the room's own result, in one place.
	 *
	 * It draws what Speak produced: a refusal (`Refusal.svelte`, the endpoint's
	 * status/code/words), the live line while an `sse` stream is still landing,
	 * the player (`@comps/Player.svelte`) over the assembled clip, and the
	 * facts the request carries (the bytes, the frames, the seconds, and the
	 * WAV container's own overhead when the stage sent raw PCM). The empty state
	 * is the room doing its job rather than a blank column: the words, the
	 * voice, Speak — here.
	 *
	 * It owns the player instance and forwards the live road to it (`push`,
	 * `end`, `release`); the room owns the fetch, the pieces and the refusal
	 * vocabulary, and hands the result down.
	 */
	import Player from "@comps/Player.svelte";
	import { FRAME_BYTES, seconds_of } from "./speech.js";
	import Refusal from "./Refusal.svelte";

	/** The room's refusal object, or null. */
	export let error = null;
	/** A request is in flight (the empty state waits for it). */
	export let busy = false;
	export let url = "";
	export let name = "";
	export let got_bytes = 0;
	export let got_format = "";
	export let got_frames = 0;
	export let got_seconds = 0;
	export let received = 0;
	export let got_chunks = 0;
	export let splice = 0;
	export let on_error = undefined;

	let player = null;
	// the player's own live road, bound up so the room's Stop knows it is running
	export let live = false;
	let landed = 0;

	$: landed_frames = Math.round(landed / FRAME_BYTES);
	$: heard = seconds_of(landed);

	export function push(samples) {
		player?.push(samples);
	}
	export function end() {
		player?.end();
	}
	export function release() {
		player?.release();
	}
	export function play() {
		return player?.play();
	}
	export function pause() {
		player?.pause();
	}
</script>

<section class="answer" class:live data-play="answer">
	{#if error}<Refusal {error} />{/if}

	{#if live}
		<p class="quiet" data-play="streaming">
			streaming — {landed} bytes · {landed_frames} of {got_frames || "…"} frames ·
			{heard.toFixed(1)} s heard
		</p>
	{/if}

	<Player
		bind:this={player}
		src={url}
		{name}
		label="the answer"
		{on_error}
		bind:live
		bind:landed
	/>

	{#if url}
		<p class="quiet" data-play="facts">
			{got_bytes} bytes as {got_format.toUpperCase()}
			{#if got_format === "flac"}
				· a FLAC body's bytes carry no sample count
			{:else}
				· {got_frames} frames · {got_seconds.toFixed(2)} s
				{#if received !== got_bytes}
					(the stage sent {received}; the WAV container adds {got_bytes - received})
				{/if}
			{/if}
		</p>
		{#if got_chunks > 1}
			<p class="quiet">
				{got_chunks} chunks · {got_chunks - 1} splice(s) of 0.25 s = {splice}
				samples — not a whole number of 1920-sample frames.
			</p>
		{/if}
	{:else if !live && !busy && !error}
		<div class="empty" data-play="empty">
			<p>Nothing spoken yet.</p>
			<p class="quiet">
				Type the words, pick a voice, and Speak — the answer plays here, and
				downloads as it lands.
			</p>
		</div>
	{/if}
</section>

<style>
	.answer {
		display: flex;
		flex-direction: column;
		gap: 0.4em;
	}
	.empty {
		border: 1px dashed var(--line, var(--border));
		border-radius: 8px;
		padding: 0.9em 0.8em;
		text-align: center;
	}
	.empty p {
		margin: 0.15em 0;
	}
	.quiet {
		opacity: 0.7;
	}
</style>
