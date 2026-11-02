<script>
	/**
	 * The head — three lines and the control surface (docs/ui/vreji.md, "The
	 * head — three lines, no headings").
	 *
	 * The caretaker's three questions, answered in the order they're asked:
	 * the verdict, the watchman, the story. No headings above them; the lines
	 * *are* the headings — structure comes from one shared grid (marker |
	 * text | trailing detail, `.lines` in island.scss), so the three answers
	 * keep one left edge and one right edge, the rhythm of the panels below.
	 * The chips and the window sit level with them, one surface visibly
	 * governing everything below — never inside one answer while the others
	 * quietly obey it.
	 *
	 * **The threshold.** First paint plays vreji's atom dialect where the head
	 * will stand — the island's one loading moment, because one gather means
	 * one of them. When the data lands the trace crossfades into the three
	 * lines: same place, same paint language, not a component swap. It plays
	 * once. `first` is false forever after the first gather — landed **or
	 * failed** (`store.js`: a first gather with no box ends the wait and says
	 * so) — so the 30s repoll can neither blank nor re-perform, and a spinner
	 * is never the last word.
	 */
	import Atoms from "@comps/Atoms.svelte";
	import Controls from "./Controls.svelte";
	import Verdict from "./Verdict.svelte";
	import Watch from "./Watch.svelte";
	import Story from "./Story.svelte";
	import { room$ } from "./store";

	// Held past the crossfade, then dropped — an animation nobody can see is
	// a rAF loop nobody asked for.
	let threshold = true;
	$: if (!$room$.first && threshold) setTimeout(() => (threshold = false), 800);
</script>

<!-- The notch discipline (docs/ui/chrome.md): the corner belongs to the gear
     by decree, and the gear stands as deep as all three answers — so the head
     starts past it and follows it out on a visit. The whole row, not just the
     answers: level with them the controls are at the far edge and pay nothing,
     stacked under them they are still in the corner, and a head whose two
     halves disagreed about their left edge would slide apart on every save.
     `.room` already said how far in this centered column stands; this owes the
     remainder. -->
<div class="head notch-clear">
	<div class="answers">
		<div class="lines" class:landed={!$room$.first}>
			<Verdict />
			<Watch />
			<Story />
		</div>
		{#if threshold}
			<div class="threshold" class:done={!$room$.first}>
				<Atoms />
			</div>
		{/if}
	</div>
	<Controls />
</div>
