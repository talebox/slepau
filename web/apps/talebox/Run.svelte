<script>
	/**
	 * **Get Talebox** — the release page, one screen, no scrolling.
	 *
	 * Reads `/release/latest` (the same signed document the app updates from)
	 * and lays every artifact out as one receipt: what it's for, the file,
	 * what it costs — and the how-to right under each band, because what you
	 * do with a download differs per band, not per page. The digests fold
	 * away under "Check what you got": they matter, but not before the
	 * download does.
	 */
	import { demo } from "@utils/demo";
	import { pacman_snippet } from "@utils/updates";
	import { share_origin } from "@utils/origin";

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
	// The pacman repo rides as `arch` artifacts — repo-add's db and files, not
	// a thing anyone downloads by hand (pacman fetches them from
	// /release/arch/). It's the *how* for the desktop row: when it's there,
	// an Arch machine should take the package from pacman, not the link.
	$: repo = rel?.artifacts.some((a) => a.kind === "arch") ?? false;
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

	<!-- Two groups, not one list: the app you install, and the server you
	     run. Same receipt shape either way; each band carries its own how,
	     right under it — the one thing that actually differs per download. -->
	{#if apk.length || desktop.length || dacru.length}
		<div class="rows">
			{#if apk.length}
				{#each apk as a, i (a.target)}
					<span class="what">{i === 0 ? "On your phone 📱" : ""}</span>
					<a class="get" href={href(a)} download={a.name}>{short(a.target)}</a>
					<span class="quiet size">{mib(a.bytes)}</span>
				{/each}
				<div class="hint">
					Your phone will warn you about installing outside a store.<br />
					That's what owning it looks like — <b>say yes</b>.
				</div>
			{/if}
			{#if desktop.length}
				{#each desktop as a, i (a.target)}
					<span class="what">{i === 0 ? "On your computer 💻" : ""}</span>
					<a class="get" href={href(a)} download={a.name}>{short(a.target)}</a>
					<span class="quiet size">{mib(a.bytes)}</span>
				{/each}
				{#if repo}
					<div class="hint">
						On Arch, let pacman keep it current — your box is a repo.<br/>
						These lines in <code>/etc/pacman.conf</code>:
						<pre><code>{pacman_snippet(share_origin())}</code></pre>
						then <code>pacman -Sy talebox-app</code>.
					</div>
				{/if}
			{/if}
			{#if dacru.length}
				{#each dacru as a, i (a.target)}
					<span class="what">{i === 0 ? "Your notes as files 📁" : ""}</span>
					<a class="get" href={href(a)} download={a.name}>{short(a.target)}</a>
					<span class="quiet size">{mib(a.bytes)}</span>
				{/each}
				<div class="hint">
					The filesystem door: your notes as plain files, in any editor.
					<pre><code>chmod +x dacru
./dacru login &lt;you&gt;
./dacru mount &lt;dir&gt;</code></pre>
					Linux only, for now.
					{#if repo}On Arch, it's in the package above.{/if}
				</div>
			{/if}
		</div>
	{/if}

	{#if nodes.length}
		<div class="rows">
			{#each nodes as a, i (a.target)}
				<span class="what">{i === 0 ? "A box of your own 🏡" : ""}</span>
				<a class="get" href={href(a)} download={a.name}>{short(a.target)}</a>
				<span class="quiet size">{mib(a.bytes)}</span>
			{/each}
			<div class="hint">
				One file is the whole server: <code>chmod +x talebox && ./talebox</code>
				— it walks you through the rest on first boot.
			</div>
		</div>
	{/if}

	<details class="verify">
		<summary>Check what you got 🔍</summary>
		<p class="quiet">
			Every download is named in a
			<a href="/release/latest">signed release document</a> — compare
			<code>b3sum</code> of your file:
		</p>
		<div class="digests">
			{#each rel.artifacts as a (a.kind + ":" + a.target + ":" + a.name)}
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
		margin-block: 3vh 0.5em;
	}
	.quiet {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.latest {
		margin-block: 1em;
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
	/* One receipt, no boxes: what · the file · what it costs, with each
	   band's how as a footnote line under it — starting under the file, so
	   the labels stay a clean column of their own. */
	.rows {
		display: grid;
		grid-template-columns: max-content max-content max-content;
		gap: 0.3em 1.2em;
		width: fit-content;
		margin: 1.2em auto;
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
		grid-column: 2 / -1;
		max-width: 36em;
		color: var(--text-muted);
		font-size: 0.9em;
		line-height: 1.5em;
		/* a band's how ends it — air before the next label */
		margin-bottom: 0.8em;
	}
	/* the pacman lines: one inset card */
	.hint pre {
		width: fit-content;
		max-width: 100%;
		margin: 0.5em 0 0.4em;
		font-size: 0.9em;
	}
	/* water.css boxes details and summary; here both are quiet lines */
	details.verify {
		margin-block: 1.5em;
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
		margin-block: 2em;
	}
</style>
