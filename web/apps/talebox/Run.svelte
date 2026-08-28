<script>
	/**
	 * **Get Talebox** — the release page, one screen, no scrolling.
	 *
	 * Reads `/release/latest` (the same signed document the app updates from)
	 * and lays every artifact out as one aligned table: what it's for, the
	 * file, what it costs. The digests fold away under "Check what you got" —
	 * they matter, but not before the download does.
	 */
	import { demo } from "@utils/demo";

	let rel;
	let looking = true;

	const mib = (n) => `${(n / 1024 / 1024).toFixed(1)} MiB`;
	/** Rust triples, shortened for humans; the full ones live in the digests. */
	const short = (t) =>
		t
			.replace("-unknown-linux-gnu", " · linux")
			.replace("-apple-darwin", " · mac")
			.replace("-pc-windows-msvc", " · windows");
	const href = (a) =>
		a.kind === "apk"
			? "/release/apk"
			: `/release/artifact/${a.kind}/${a.target}`;

	// Fiction, for looking at the page (@utils/demo): `?demo` shows a
	// published release on a dev box that never built one. Dev builds only.
	const d = demo("release");
	(d
		? Promise.resolve(d)
		: fetch("/release/latest").then((r) => (r.ok ? r.json() : undefined))
	)
		.then((v) => (rel = v))
		.catch(() => {})
		.finally(() => (looking = false));

	$: when = rel && new Date(rel.built_secs * 1000).toLocaleDateString();
	$: apk = rel?.artifacts.filter((a) => a.kind === "apk") ?? [];
	$: desktop = rel?.artifacts.filter((a) => a.kind === "desktop") ?? [];
	$: dacru = rel?.artifacts.filter((a) => a.kind === "dacru") ?? [];
	$: nodes = rel?.artifacts.filter((a) => a.kind === "node") ?? [];
	// Two groups, not one list: the app you install, and the server you run.
	// The download is the same shape either way; what differs is what you
	// do with it after, so each carries its own hint.
	$: app_bands = [
		["On your phone \ud83d\udcf1", apk],
		["On your computer \ud83d\udcbb", desktop],
		["Your notes as files \ud83d\udcc1", dacru],
	].filter(([, list]) => list.length);
	$: box_bands = [["A box of your own 🏡", nodes]].filter(
		([, list]) => list.length,
	);
</script>

<h1>Get Talebox.</h1>

{#if looking}
	<p class="quiet">Looking for the latest release…</p>
{:else if !rel || !rel.artifacts.length}
	<p>Nothing published here yet.</p>
	<p class="quiet">
		Whoever runs this box hasn't shipped a release — ask them to.
	</p>
{:else}
	<!-- One small header: the fact line, then the notes as their own block —
	     notes can run long, so they get a bounded column, not a bolded tail. -->
	<header class="latest">
		<p class="quiet meta">
			Latest <code>{rel.version}</code> · built <code>{when}</code>
		</p>
		{#if rel.notes}
			<p class="notes">{rel.notes}</p>
		{/if}
	</header>

	<!-- The link is the platform — the one thing you're actually choosing;
	     the filename repeats per band and the `download` attribute carries it. -->
	{#if app_bands.length}
		<div class="rows">
			{#each app_bands as [label, artifacts] (label)}
				{#each artifacts as a, i (a.kind + a.target)}
					<span class="what">{i === 0 ? label : ""}</span>
					<a class="get" href={href(a)} download={a.name}>{short(a.target)}</a>
					<span class="quiet size">{mib(a.bytes)}</span>
				{/each}
			{/each}
		</div>
		{#if apk.length}
			<p class="quiet hint">
				Your phone will warn you about installing outside a store.<br />
				That's what owning it looks like — <b>say yes</b>.
			</p>
		{/if}
		{#if dacru.length}
			<p class="quiet hint">
				The filesystem door: your notes as plain files, in any editor.
				<code>chmod +x dacru</code>, <code>./dacru login &lt;you&gt;</code>, then
				<code>./dacru mount &lt;dir&gt;</code>. Linux only, for now.
			</p>
		{/if}
	{/if}

	{#if box_bands.length}
		<div class="rows">
			{#each box_bands as [label, artifacts] (label)}
				{#each artifacts as a, i (a.kind + a.target)}
					<span class="what">{i === 0 ? label : ""}</span>
					<a class="get" href={href(a)} download={a.name}>{short(a.target)}</a>
					<span class="quiet size">{mib(a.bytes)}</span>
				{/each}
			{/each}
		</div>
		<p class="quiet hint">
			One file is the whole server: <code>chmod +x talebox && ./talebox</code>
			— it walks you through the rest on first boot.
		</p>
	{/if}

	<details class="verify">
		<summary>Check what you got 🔍</summary>
		<p class="quiet">
			Every download is named in a
			<a href="/release/latest">signed release document</a> — compare
			<code>b3sum</code> of your file:
		</p>
		<div class="digests">
			{#each rel.artifacts as a (a.kind + a.target)}
				<div class="entry">
					<span class="quiet">{a.kind}/{a.target}</span>
					<code class="digest">{a.digest}</code>
				</div>
			{/each}
		</div>
	</details>
{/if}

<p class="home"><a href="/">← Home</a></p>

<style>
	h1 {
		margin-block: 10vh 0.5em;
	}
	.quiet {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.latest {
		margin-block: 1.5em;
	}
	.latest .meta {
		margin-block: 0;
	}
	/* Release notes: whatever was written, in a readable column — kept
	   apart from the fact line, wraps instead of stretching the page. */
	.latest .notes {
		max-width: 34em;
		margin: 0.6em auto 0;
		line-height: 1.5;
		font-style: italic;
		white-space: pre-line;
		overflow-wrap: anywhere;
	}
	/* One table, no boxes: label · file · what it costs, aligned. */
	.rows {
		display: grid;
		grid-template-columns: max-content max-content max-content;
		gap: 0.3em 1.2em;
		width: fit-content;
		margin: 2em auto;
		align-items: baseline;
		text-align: left;
	}
	.what {
		text-align: right;
	}
	.get {
		font-weight: bold;
	}
	/* numbers line up on the right, like a receipt */
	.size {
		text-align: right;
	}
	.hint {
		max-width: 34em;
		margin-inline: auto;
		line-height: 1.6em;
	}
	/* water.css boxes details and summary; here both are quiet lines */
	details.verify {
		margin-block: 2em;
		background: none;
		border: none;
		padding: 0;
	}
	details.verify summary {
		cursor: pointer;
		color: var(--text-muted);
		width: fit-content;
		margin-inline: auto;
		background: none;
		padding: 0;
	}
	.digests {
		display: flex;
		flex-direction: column;
		gap: 0.8em;
		width: fit-content;
		margin: 1.5em auto;
		text-align: left;
	}
	.entry {
		display: flex;
		flex-direction: column;
		line-height: 1.5;
	}
	code.digest {
		font-size: 0.7em;
		background: none;
		padding: 0;
		color: var(--text-muted);
		/* one click takes the whole digest, wrapped or not */
		user-select: all;
		word-break: break-all;
	}
	.home {
		margin-block: 3em;
	}
</style>
