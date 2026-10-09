<script>
	/**
	 * The playground front door — three rooms, one sentence each.
	 * `/play` itself; the rooms live at `/play/{hue,gears,atoms}`.
	 */
	import { Link } from "routing";

	export let rooms = [];
</script>

<div class="door">
	<h1>Play</h1>
	<p>
		Sandboxes for the design docs: the palette, the two motion vocabularies,
		the family map, and the no-photo marks. Turn the knobs until each feels
		right; when they stop moving, the values land in the code and these pages
		can go.
	</p>
	<ul>
		{#each rooms as [path, label, blurb]}
			<li>
				<Link to={path}>{label}</Link> — {blurb}
			</li>
		{/each}
	</ul>
</div>

<style>
	.door {
		max-width: 44em;
		margin: 0 auto;
		padding: 1em;
	}
	h1 {
		margin: 0 0 0.3em;
	}
	p {
		opacity: 0.8;
	}
	ul {
		list-style: none;
		padding: 0;
	}
	li {
		margin: 0.5em 0;
	}
	li a {
		font-weight: bold;
		text-decoration: none;
		color: var(--text-main);
	}
	li a:hover {
		text-decoration: underline;
	}
</style>
