<script context="module">
	// **One name, one identity** (`@utils/identity`): the hash, the mark and the
	// hue live in one module, so the disc here, a bubble's tint and the pane
	// behind them can never disagree about what colour a name is. Re-exported
	// from here because that is where they have always been read from — the
	// playground's marks room (`apps/play/Marks.svelte`), `fed_map.js`'s
	// households' twin, and the transcript's pane.
	import { fnv1a, mark_of, hue_of } from "@utils/identity"
	export { fnv1a, mark_of, hue_of }
</script>

<script>
	/**
	 * Your face, everywhere the system shows one: the masthead button (28),
	 * the identity card (52), your account page (96).
	 *
	 * No photo is the normal state, not an error — so it must never render as
	 * one. An `<img src="">` is exactly that error: browsers hide it politely,
	 * but WebKit (the Tauri app) paints the broken-image state and the alt
	 * text over the disc. Instead, no photo gets a *mark*: one of four small
	 * SVGs, drawn in a hue that is yours. Both are picked from a hash of your
	 * username, so every device and every member sees the same mark for the
	 * same name, with nothing stored anywhere.
	 *
	 * The marks speak the house language — atoms, an orbit, a gear, a wave —
	 * and the disc takes the palette's paint profile (`--paint-l`, same
	 * lightness/chroma family as the status tones), so it sits right in both
	 * themes. The motif is cut from the disc in the ground colour, same move
	 * as the machine's engraving.
	 */
	import { fade } from "svelte/transition";
	import { user_claims, user_promise } from "@stores/user";
	// A face is an `<img>` — so its rungs are asked over the core's loopback origin
	// (`@utils/origin::media_url`, and `media_srcset` for the ladder's candidates),
	// not the webview's scheme door.
	import { media_srcset, media_url } from "@utils/origin";

	/** Pixel size for both axes. The masthead wants ~28; the identity card
	 *  keeps 52 — it is a corner card, not a portrait. */
	export let size = 80;
	/** Somebody else's face. Left out, this is *you* — the claims in the
	 *  store. Given a `user` (and their `photo`, if they have one), the same
	 *  disc, the same mark, the same hue: chunk's sharing row and the identity
	 *  card must not disagree about what a person looks like. */
	export let user = undefined;
	export let photo = undefined;

	// `user_claims` fills in *after* mount on a fresh load — the promise is
	// the moment it has an answer, and reassigning is what Svelte can see.
	let claims = user_claims;
	user_promise.then((v) => (claims = { ...v.claims })).catch(() => {});
	// Whose face this is: the prop when given, you when not.
	$: subject = user ? { user, photo } : claims;

	$: mark = mark_of(subject.user ?? "");
	$: hue = hue_of(subject.user ?? "");
	/**
	 * The photo id whose bytes wouldn't come — keyed on the id, so a new
	 * photo is cold by construction. A photo the door won't serve (a cold
	 * rung's `202`, bytes gone, a refusal) shows your *mark* instead: the
	 * disc is never the browser's torn-image glyph with your username over
	 * it, and "no photo" and "no photo yet" read the same, which is the
	 * whole point of the mark.
	 */
	let missed;
</script>

{#if subject.photo && missed !== subject.photo}
	<!--
	  Sizes are ladder values (125/250/500), not the CSS pixel sizes they serve:
	  bounds quantize *up*, so `max=80_2` named an artifact the service never
	  builds and the srcset paths were missing the service prefix entirely.
	-->
	<img
		class="photo"
		in:fade
		alt={subject.user ?? "user"}
		style={`width:${size}px;height:${size}px;--mark-h:${hue};`}
		src={media_url(`/kurji/kurji/${subject.photo}?max=125_2`)}
		srcset={media_srcset(`/kurji/kurji/${subject.photo}?max=125_2,
			/kurji/kurji/${subject.photo}?max=250_2 2x,
			/kurji/kurji/${subject.photo}?max=500_2 3x`)}
		on:error={() => (missed = subject.photo)}
	/>
{:else}
	<svg
		class="photo"
		in:fade
		role="img"
		aria-label={subject.user ?? "user"}
		width={size}
		height={size}
		viewBox="0 0 48 48"
		style={`--mark-h:${hue};`}
	>
		<circle class="disc" cx="24" cy="24" r="24" />
		{#if mark === 0}
			<!-- atoms -->
			<circle class="ink" cx="18.5" cy="21" r="6.5" />
			<circle class="ink" cx="31" cy="16.5" r="3.5" />
			<circle class="ink" cx="27.5" cy="31.5" r="4.5" />
		{:else if mark === 1}
			<!-- orbit -->
			<circle class="line" cx="24" cy="24" r="10" stroke-width="2.5" />
			<circle class="ink" cx="29.7" cy="15.8" r="3.5" />
		{:else if mark === 2}
			<!-- gear: a serrated ring around a hub -->
			<circle
				class="line"
				cx="24"
				cy="24"
				r="9.5"
				stroke-width="5"
				stroke-dasharray="3.73"
			/>
			<circle class="ink" cx="24" cy="24" r="3.75" />
		{:else}
			<!-- wave -->
			<path
				class="line"
				d="M 9 26 q 5 -11 10 0 t 10 0 t 10 0"
				stroke-width="3"
				stroke-linecap="round"
			/>
		{/if}
	</svg>
{/if}

<style>
	.photo {
		flex: 0 0 auto;
		border-radius: 999px;
		/* So that the image doesn't stretch. **And no ground behind it**: an
		   element's own background shows through the antialiased edge of its
		   rounded clip, and that ground would be your hue (`--mark-h`) — a 1px
		   ring around the face, plainly a light blue one for the names whose
		   hue lands there, three device pixels wide on a phone (owner,
		   2026-10-06: *why is there what looks like a light blue outline on
		   this image*). The no-photo branch needs none: its disc is a shape it
		   draws (`circle.disc`), and a photo still loading shows the page's
		   ground for the beat it takes. */
		object-fit: cover;
	}


	.disc {
		fill: oklch(var(--paint-l, 0.55) 0.16 var(--mark-h, 150));
	}
	.ink {
		fill: var(--background, #fff);
	}
	.line {
		fill: none;
		stroke: var(--background, #fff);
	}
</style>
