<script>
	/**
	 * **Download** — a body, as the family fetches it: one glyph, and where there
	 * is room, the thing's own word.
	 *
	 * Both places that offer a save had it as prose until the pointer found it: a
	 * pill said `download` in its own ink at the end of the strip, and the
	 * workbench said `whole .vtt` / `whole .txt` in a row of buttons without
	 * looking like one. This is the one spelling — a border, a drawn mark (the
	 * same family as the pill's ▷ and ‖) and an optional label — so a download
	 * reads as a control wherever it stands, in a chip's size or a strap's.
	 *
	 * It stays an `<a download>` and not a handler: a save-as, a right-click and
	 * a middle-click are the browser's, and the doors answer with the record's
	 * own name, so the file lands spelled.
	 *
	 * **No label is not no name.** A pill has room for the mark only, so the
	 * hover text and the accessible name carry the words — a button a person
	 * cannot read is not quiet, it is broken.
	 */
	/** where the body is */
	export let href = "";
	/** the filename to save as; `""` takes the door's own answer */
	export let name = "";
	/** the word beside the mark; `""` is the mark alone */
	export let label = "";
	/** what it fetches — hover text, and the accessible name when there is no label */
	export let title = "download";
	/** a full-width strap (the workbench) rather than a chip (a strip) */
	export let strip = false;
	/** draw no box of its own — for a button that is one side of a strip the
	 *  caller already draws (`strips` of two, one border) */
	export let boxed = true;
</script>

<a
	class="get"
	class:strip
	class:bare={!boxed}
	{href}
	download={name || ""}
	{title}
	aria-label={label ? undefined : title}
	data-play="download"
>
	<!-- the mark: an arrow into a tray, stroked in the current ink — no image, no
	     sprite, and the same weight as the transport's own marks. The viewBox is
	     **cropped to the ink** (the drawing's own margins were a second inset on
	     top of the box's), so the mark fills the square it is given. -->
	<svg class="glyph" viewBox="1 0.8 10 10.4" aria-hidden="true" focusable="false">
		<path d="M6 1.4v6.1M3.3 5.2 6 8l2.7-2.8M1.7 10.4h8.6" />
	</svg>
	{#if label}<span class="words">{label}</span>{/if}
</a>

<style>
	/* **A mark, not a button-shaped button** (owner, 2026-11-01: *naked, no
	   weird border, same size as the play button*). It stands beside the
	   transport's ▷ in a pill, so it wears the same box — one glyph of the same
	   weight, no outline, quiet ink that comes up on hover. The border it used
	   to draw made a second shape competing with the one that means something.
	   Its edges are its own quiet; a thumb still gets the whole square. */
	.get {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 0.35em;
		width: 1.75em;
		height: 1.75em;
		padding: 0;
		border: 0;
		border-radius: 0.4em;
		color: inherit;
		text-decoration: none;
		line-height: 1;
		opacity: 0.55;
		transition: opacity 0.12s ease;
	}
	.get:hover,
	.get:focus-visible {
		opacity: 1;
	}
	.glyph {
		flex: 0 0 auto;
		/* **The mark fills its box** (owner, 2026-11-01: still too small for the
		   square it sits in). A 1.75em target with a 0.9em mark leaves a ring of
		   nothing that reads as a mistake; this is the largest the tray can be
		   before its corners touch the box's own radius. */
		width: 1.25em;
		height: 1.25em;
		fill: none;
		stroke: currentColor;
		stroke-width: 0.9;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	/* **The strap**: the workbench has the width, so the mark and the word start
	   at the same edge as the facts beside them and the row is the target. */
	.strip {
		display: flex;
		justify-content: flex-start;
		width: 100%;
		box-sizing: border-box;
		padding: 0.34em 0.55em;
		border-radius: 6px;
		text-align: left;
	}
	/* **Bare**: the caller draws the box (a strip holding two of these), so the
	   button is only its mark and its word — and the divider between them is the
	   caller's too, because two boxes inside one box is a double border. */
	.bare {
		flex: 1 1 0;
		/* a strip's side is its box's business, not a square's */
		width: auto;
		height: auto;
		border: 0;
		border-radius: 0;
		padding: 0.34em 0.55em;
		opacity: 0.72;
	}
	.bare:hover,
	.bare:focus-visible {
		opacity: 1;
	}
	.words {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
