<script>
	/**
	 * **Get Talebox** — the release page, one screen, no scrolling.
	 *
	 * Reads `/release/latest` (the same signed document the app updates from)
	 * and shows **the band for the machine reading the page** — the Android
	 * app on a phone, the Arch Linux package on a Linux desktop — plus the
	 * server and the filesystem door, which are not apps and are offered to
	 * everyone. A device the release carries nothing for gets one honest
	 * sentence saying so and what the family does ship, never a download it
	 * cannot install. A browser has only its user-agent to make that guess
	 * with (`device.js`), so the Linux one is labelled as the guess it is.
	 *
	 * "One screen" is the contract: a visitor takes one band, and the digests
	 * still fold away under "Check what you got".
	 */
	import { demo } from "@utils/demo";
	import { pacman_snippet } from "@utils/updates";
	import { share_origin } from "@utils/origin";
	import {
		app_for,
		device_kind,
		guess_says,
		ships_clause,
	} from "./device.js";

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

	// A browser knows one thing about the machine reading the page: its
	// user-agent. That is a guess, and `guess_says` says where it can be wrong
	// (a Linux browser cannot name its distribution).
	const kind = device_kind(navigator.userAgent);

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
	$: artifacts = rel?.artifacts ?? [];
	// The app this device takes, if the head carries one.
	$: app = app_for(artifacts, kind);
	// What the family's head actually ships, in words — the sentence an
	// unmatched device is owed in place of a download.
	$: what_ships = ships_clause(artifacts);
	// The Linux package, when the visitor is not the machine it fits.
	$: linux_pkg = artifacts.some(
		(a) => a.kind === "desktop" && a.target.includes("linux"),
	);
	$: nodes = artifacts.filter((a) => a.kind === "node");
	$: dacru = artifacts.filter((a) => a.kind === "dacru");
	// The pacman repo rides as `arch` artifacts — repo-add's db and files, not
	// a thing anyone downloads by hand (pacman fetches them from
	// /release/arch/). It's the *how* for the desktop band: when it's there,
	// an Arch machine should take the package from pacman, not the link.
	$: repo = artifacts.some((a) => a.kind === "arch");
</script>

<h1>Get Talebox.</h1>

{#if looking}
	<p class="quiet">Looking for the latest release…</p>
{:else if !rel || !artifacts.length}
	<p>Nothing published on this box yet.</p>
	<p class="quiet">
		A box serves a release once one is deployed to it — ask whoever runs
		this box to publish one, and the apps land here.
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

	<!-- The app for *this* device, or the one sentence that says there is
	     none. One band, not a catalogue: a phone is never offered the desktop
	     package, and a machine with no build is never offered someone else's. -->
	{#if app}
		<div class="rows">
			{#if app.kind === "apk"}
				<span class="what">On your phone 📱</span>
				<a class="get" href={href(app)} download={app.name}>{short(app.target)}</a>
				<span class="quiet size">{mib(app.bytes)}</span>
				<div class="hint">
					{#if guess_says(kind)}<p class="guess">{guess_says(kind)}</p>{/if}
					Your phone will warn you about installing outside a store.<br />
					That's what owning it looks like — <b>say yes</b>.
				</div>
			{:else}
				<span class="what">On your computer 💻</span>
				<a class="get" href={href(app)} download={app.name}>{short(app.target)}</a>
				<span class="quiet size">{mib(app.bytes)}</span>
				<div class="hint">
					{#if guess_says(kind)}<p class="guess">{guess_says(kind)}</p>{/if}
					{#if kind === "linux"}
						{#if repo}
							On Arch, let pacman keep it current — your box is a repo.<br />
							These lines in <code>/etc/pacman.conf</code>:
							<pre><code>{pacman_snippet(share_origin())}</code></pre>
							then <code>pacman -Sy talebox-app</code>, or install the
							file with <code>pacman -U</code>.
						{:else}
							Install it with <code>pacman -U</code>.
						{/if}
					{:else}
						This is the build for your machine.
					{/if}
				</div>
			{/if}
		</div>
	{:else}
		<p class="nothing">
			{#if kind === "ios"}
				No iOS app — this family ships {what_ships}.
			{:else}
				Nothing for your machine yet — this family ships {what_ships}.
			{/if}
		</p>
		{#if linux_pkg && kind !== "linux"}
			<p class="quiet narrow">
				The <code>.pkg.tar.zst</code> in this release is an Arch Linux
				package — it only installs on Arch.
			</p>
		{/if}
	{/if}

	<!-- The server and the filesystem door: not apps for a device, so they are
	     offered to everyone, each with its own how. -->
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

	{#if dacru.length}
		<div class="rows">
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
				{#if repo && kind === "linux"}On Arch, it's in the package above.{/if}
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
			{#each artifacts as a (a.kind + ":" + a.target + ":" + a.name)}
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
	/* A guess said out loud, before the how-to it changes. */
	.hint .guess {
		margin: 0 0 0.4em;
		font-style: italic;
	}
	/* the pacman lines: one inset card */
	.hint pre {
		width: fit-content;
		max-width: 100%;
		margin: 0.5em 0 0.4em;
		font-size: 0.9em;
	}
	/* No band matches this machine: one sentence, not a shrug. */
	.nothing {
		max-width: 34em;
		margin: 1.4em auto 0;
		text-align: center;
	}
	.narrow {
		max-width: 30em;
		margin: 0.6em auto 0;
		text-align: center;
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
