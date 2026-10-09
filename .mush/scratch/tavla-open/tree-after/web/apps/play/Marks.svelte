<script>
	/**
	 * The marks room — the generated "no photo" identity from
	 * `@comps/UserImg.svelte`, laid out flat so it can be judged whole.
	 *
	 * Same two rules as the other rooms: name-driven discs mount the **real
	 * component** (`UserImg`, fed a `user` prop), and the hash is the **real
	 * hash** (`fnv1a`/`mark_of`/`hue_of`, exported from the same file) — the
	 * only playground-local piece is `Mark.svelte`, which draws an arbitrary
	 * mark × hue cell the real component has no reason to offer.
	 *
	 * The sample names are hardcoded: the only member the frontend can
	 * cheaply name is *you* (`@stores/user`'s claims) — the household roster
	 * sits behind the admin door — so you go first when logged in, and a
	 * made-up household fills the rest of the table.
	 */
	import UserImg, { fnv1a, mark_of, hue_of } from "@comps/UserImg.svelte";
	import { user_promise } from "@stores/user";
	import Mark from "./Mark.svelte";

	const MARK_NAMES = ["atoms", "orbit", "gear", "wave"];
	const HUES = Array.from({ length: 12 }, (_, i) => i * 30);

	let name = "ada";
	$: mark = mark_of(name);
	$: hue = hue_of(name);
	// The grid cell the name lands nearest to, so the sweep and the live
	// disc read as one picture.
	$: near = (Math.round(hue / 30) % 12) * 30;

	// A stand-in household. If you're logged in, you go first.
	let names = ["ada", "linus", "grace", "mira", "sol", "june", "felix", "wren"];
	let you = null;
	user_promise
		.then((u) => {
			if (u.logged_in) {
				you = u.claims.user;
				names = [you, ...names.filter((n) => n !== you)];
			}
		})
		.catch(() => {});
</script>

<div class="play-room">
	<h1>Marks</h1>
	<p>
		The face a member gets before a photo: one of four marks and a hue,
		both from a hash of the name — same everywhere, nothing stored. Type a
		name and watch where it lands.
	</p>

	<section>
		<h2>Try a name</h2>
		<div class="try">
			<label>
				Name:
				<input bind:value={name} placeholder="anyone" />
			</label>
			<div class="live">
				<UserImg user={name} size={80} />
				<UserImg user={name} size={28} />
				<code>{MARK_NAMES[mark]} · hue {hue}° · {fnv1a(name).toString(16)}</code>
			</div>
		</div>
	</section>

	<section>
		<h2>The whole space</h2>
		<p>All four marks across the wheel — the cell your name is closest to is ringed.</p>
		<div class="grid">
			{#each MARK_NAMES as mname, m}
				<div class="grid-row">
					<code class="row-label">{mname}</code>
					{#each HUES as h}
						<span class="cell" class:near={m === mark && h === near}>
							<Mark mark={m} hue={h} size={36} />
						</span>
					{/each}
				</div>
			{/each}
		</div>
	</section>

	<section>
		<h2>A household</h2>
		<p>Names side by side, the way a sharing row or a member list sees them.</p>
		<ul class="people">
			{#each names as n}
				<li>
					<UserImg user={n} size={48} />
					<span class="who">
						<b>{n}{n === you ? " (you)" : ""}</b>
						<code>{MARK_NAMES[mark_of(n)]} · {hue_of(n)}°</code>
					</span>
				</li>
			{/each}
		</ul>
	</section>
</div>

<style>
	section {
		margin: 1.5em 0;
	}
	h2 {
		margin: 0 0 0.3em;
	}
	section > p {
		margin: 0 0 0.75em;
		opacity: 0.8;
	}
	.try {
		display: flex;
		gap: 1.5em;
		align-items: center;
		flex-wrap: wrap;
	}
	.try label {
		display: flex;
		gap: 0.5em;
		align-items: center;
	}
	.live {
		display: flex;
		gap: 0.75em;
		align-items: center;
	}
	.live code {
		opacity: 0.8;
	}
	.grid {
		display: flex;
		flex-direction: column;
		gap: 0.4em;
		overflow-x: auto;
	}
	.grid-row {
		display: flex;
		gap: 0.4em;
		align-items: center;
	}
	.row-label {
		flex: 0 0 3.5em;
		opacity: 0.8;
	}
	.cell {
		display: flex;
		border-radius: 999px;
		outline: 2px solid transparent;
		outline-offset: 2px;
	}
	.cell.near {
		outline-color: var(--text-main, #000);
	}
	.people {
		list-style: none;
		padding: 0;
		margin: 0;
		display: flex;
		flex-direction: column;
		gap: 0.5em;
	}
	.people li {
		display: flex;
		gap: 0.75em;
		align-items: center;
	}
	.who {
		display: flex;
		flex-direction: column;
	}
	.who code {
		opacity: 0.8;
		font-size: 0.85em;
	}
</style>
