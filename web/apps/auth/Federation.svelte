<script>
	/**
	 * **The family page** — every federation action lives here now.
	 *
	 * The ceremonies used to be four separate pages, each fetching the same
	 * doc, each repeating the solo-box state, the root-key warning and a
	 * trail of cross-links. Now this page fetches the doc once and mounts
	 * each ceremony as a section; the shared furniture appears exactly once,
	 * and the only other federation page is the tutorial (`/fed/how`).
	 */
	import { Link } from "routing";
	import { at } from "./base";
	import { notifications } from "@stores/notifications";
	import { hue_of } from "@utils/fed_map";
	import { plural } from "@utils/utils";
	import FedMap from "@comps/FedMap.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { demo } from "@utils/demo";
	import { is_offline } from "@utils/network";
	import Offline from "@comps/Offline.svelte";
	import { share_origin } from "@utils/origin";
	import { pair_link } from "@utils/pair";
	import { qr_svg } from "@utils/qr";
	import { actions, refusal } from "./store";
	import { clean_code, code_from_search, device_name, pair_payload } from "../talebox/pair.js";
	import { hand_key, sign_with } from "../talebox/keys.js";
	import { admit, forget as forget_row, roster_of } from "./roster.js";
	import NodeInvites from "./NodeInvites.svelte";
	import Flip from "./Flip.svelte";
	import Pins from "./Pins.svelte";
	import RootKey from "./RootKey.svelte";

	let doc;
	/** The record can't be read: the core says there is no box. One line, and
	 * the page stops there — the ceremonies below all write to a box anyway. */
	let offline = false;
	// A joining node is a human staring at "Waiting for approval…", so the
	// count must not be missable from here. It rides on the doc view rather
	// than a second request: auth rate-limits 2/s per IP, and a page that asks
	// twice for one header is a page that 429s on a slow phone.
	$: waiting = doc?.waiting ?? 0;

	function refresh() {
		// Fiction, for looking at the page (@utils/demo): the federated state
		// on a `dev up` box of one. Dev builds only — in production this is
		// always undefined and the branch folds away.
		const d = demo("fed");
		if (d) {
			doc = d;
			return Promise.resolve();
		}
		return actions
			.get_fed()
			.then((v) => v.json())
			.then((v) => {
				check_shape(v);
				doc = v;
				offline = false;
			})
			.catch((e) => {
				if (is_offline(e)) offline = true;
				else notifications.addError(refusal(e));
			});
	}

	// The app once threw `TypeError: … 'i.length'` from this page — a doc
	// arriving without its arrays, cause still unknown (not version skew,
	// not a failed fetch). Log the body whole, once, so the next sighting
	// names it; the guards below keep the page standing meanwhile.
	let misshapen_logged = false;
	function check_shape(v) {
		if (misshapen_logged || !v?.federated) return;
		if (Array.isArray(v.nodes) && Array.isArray(v.datasets)) return;
		misshapen_logged = true;
		console.error("fed doc arrived misshapen:", JSON.stringify(v));
	}

	// Household then name — households come out contiguous, and the same
	// doc always reads the same way.
	function by_household(nodes) {
		const m = new Map();
		for (const n of [...(nodes ?? [])].sort(
			(a, b) =>
				a.household.localeCompare(b.household) || a.name.localeCompare(b.name),
		))
			m.set(n.household, [...(m.get(n.household) ?? []), n]);
		return [...m.entries()];
	}
	$: all_nodes = Array.isArray(doc?.nodes) ? doc.nodes : [];
	$: households = doc?.federated ? by_household(all_nodes) : [];

	/**
	 * **The keeper's one thing to hand a device**: one string carrying the
	 * family's root public key *and* every address a box of it answers on —
	 * the link a phone's stock camera can open (the box answers `/pair`,
	 * `slepau/talebox/src/pair.rs`, and prints the same string to paste), the
	 * string the app's first screen takes, the one `dacru login --family`
	 * takes. **One square to scan, one string to copy** — a second spelling
	 * would be a second thing to explain, and the link already carries both
	 * halves (owner, 2026-11-02).
	 *
	 * It lives here, on the super's family page, and not on a member's Home:
	 * pairing is the keeper's job, and a QR every member meets every time they
	 * open the app is clutter, not a door.
	 *
	 * `pair.js` is the one producer of that string, and its cell
	 * (`web/common/utils/pair_qr.test.js`) pins that the square carries exactly
	 * that payload.
	 */
	$: my_addrs = (all_nodes.find((n) => n.is_me)?.addrs ?? []).filter(Boolean);
	$: pair = doc?.root
		? { link: pair_link(doc.root, my_addrs, share_origin()) }
		: undefined;
	$: link_qr = pair ? qr_svg(pair.link) : "";

	/** Which copy button just answered, and whether it answered yes. */
	let copied = "";
	let copied_ok = true;
	let copy_timer;
	function copy(text, what) {
		(navigator.clipboard?.writeText(text) ?? Promise.reject()).then(
			() => {
				copied = what;
				copied_ok = true;
			},
			() => {
				copied = what;
				copied_ok = false;
			},
		);
		clearTimeout(copy_timer);
		copy_timer = setTimeout(() => (copied = ""), 1400);
	}
	const copy_says = (what) =>
		copied === what ? (copied_ok ? "Copied ✓" : "✗") : "Copy";

	/**
	 * **Which phones this box can ring** — the keeper's one read that makes a
	 * silent phone diagnosable, and the reason this section is on the page at
	 * all (`docs/notifications.md`).
	 *
	 * `undefined` is still in flight, `[]` is the door truly answering none,
	 * and `wake_failed` is the door not answering at all — an empty answer and
	 * a failed fetch are two different sentences, never one lie.
	 */
	let wake;
	let wake_failed = false;
	function load_wake() {
		return actions
			.get_wake()
			.then((v) => v.json())
			.then((v) => {
				wake = v;
				wake_failed = false;
			})
			.catch(() => (wake_failed = true));
	}
	load_wake();

	/**
	 * **Screens** (`docs/vidni.md` §7.9, §7.13) — a television cannot type, so a
	 * device with no session draws six characters and a hand here approves them.
	 * The act is a *one-time* one, so it lives where the one-time things do
	 * (`NodeInvites`, the root key, the pins), beside the invite link: same six
	 * characters, same 60 s, same binding to the screen's own key, same hand's
	 * signature — `slepau/auth/src/ends/pair.rs` is untouched.
	 *
	 * **The roster** is what this hand admitted (`./roster.js`): its name, its
	 * key's short form, when it was admitted, and *Forget* — the door resolves
	 * the short form to the key and revokes it on every slepau at once.
	 */
	let screens = roster_of();
	let pair_code = code_from_search();
	let pair_said = "";
	let busy = false;

	/** One JSON answer, refusal and all — a door's sentence is the body, so it
	 *  is read before anything is decided. */
	async function post(path, body, method = "POST") {
		const r = await fetch(path, {
			method,
			credentials: "same-origin",
			headers: body === null ? {} : { "content-type": "application/json" },
			body: body === null ? undefined : JSON.stringify(body),
		});
		const text = await r.text();
		let parsed = text;
		try {
			parsed = text ? JSON.parse(text) : null;
		} catch {
			// a refusal is a plain sentence, and it stays one
		}
		return { status: r.status, ok: r.ok, body: parsed };
	}

	const sentence_of = (answer) => {
		if (typeof answer.body === "string" && answer.body) return answer.body;
		if (answer.body && typeof answer.body.why === "string") return answer.body.why;
		return `The box answered ${answer.status}.`;
	};

	/**
	 * **Pair a screen** (§7.9) — the hand's half, and the whole reason a
	 * television never needs a keyboard. The code is read from the wall, the box
	 * says which key it is bound to, and the hand signs `{device_pub, name, at}`
	 * with its own key. That key enrols through the door a login already uses, so
	 * `only a family member's signature approves` is a fact about the roster and
	 * not about a cookie.
	 */
	async function approve_screen() {
		const code = clean_code(pair_code);
		if (!code) {
			pair_said = "Six characters, from the screen.";
			return;
		}
		busy = true;
		pair_said = "";
		try {
			const facts = await post(`/auth/pair/${code}`, null, "GET");
			if (!facts.ok) throw new Error(sentence_of(facts));
			const key = await hand_key();
			const enrolled = await post("/auth/user/device", { key: key.public });
			if (!enrolled.ok) throw new Error(sentence_of(enrolled));
			const at = Date.now();
			const payload = pair_payload(facts.body.device_pub, facts.body.name ?? "", at);
			const sig = await sign_with(key, payload);
			const approved = await post(`/auth/pair/${code}/approve`, {
				at,
				by: key.public,
				sig,
			});
			if (!approved.ok) throw new Error(sentence_of(approved));
			const name = facts.body.name || device_name(facts.body.device_pub);
			// **the roster's row** — the same short form the cue addresses and the
			// forget door resolves, the name the screen suggested, and when
			screens = admit({ pub: facts.body.device_pub, name, at });
			pair_said = `Paired${name ? ` ${name}` : ""}. The screen will join your screens in a moment.`;
			pair_code = "";
		} catch (e) {
			pair_said = e?.message ?? "The box wouldn't take that.";
		} finally {
			busy = false;
		}
	}

	/** **Forget this screen** (§7.9, §7.10 item 3): the roster forgets the key
	 *  the screen's session names, and the screen is nobody at its next request —
	 *  on every slepau at once, while this hand stays signed in. */
	async function forget_screen(target) {
		if (!target) return;
		busy = true;
		try {
			const answer = await post("/auth/user/device/forget", { device: target });
			if (!answer.ok) throw new Error(sentence_of(answer));
			screens = forget_row(target);
			pair_said = `${target} forgotten. It will ask for a code again.`;
		} catch (e) {
			pair_said = e?.message ?? "The box wouldn't forget that screen.";
		} finally {
			busy = false;
		}
	}

	function pair_key(e) {
		if (e.key === "Enter") approve_screen();
	}

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Federation</h1>

<div class="container">
	{#if offline}
		<Offline />
	{/if}
	{#if doc && !doc.federated}
		<div class="slice plain">
			<h2>Your box is on its own.</h2>
			<p>{doc.why}</p>
			<p class="hint">
				No rush — every family starts as one box. This page gets
				interesting at two.
			</p>
			<!-- No map here on purpose: this page shows what *is*, and what is
			     is one box. The fictional family lives in the tour. -->
			<p class="hint">
				Inviting your first box starts the family —
				<Link to={at("/fed/how")}>How this family works</Link>
			</p>
		</div>

		<details class="slice" open={!!waiting}>
			<summary>
				<b>Invite a box</b>
				{#if waiting}<span class="badge">{waiting} waiting</span>{/if}
			</summary>
			<NodeInvites {doc} {refresh} />
		</details>
	{:else if doc}
		<!-- The map, then the vitals — the one line the page owes you —
		     then the inventory: expand a box for its details. -->
		<div class="slice plain">
			<FedMap doc={doc} max="28rem" />
			<p class="vitals">
				<b>
					{all_nodes.length}
					{all_nodes.length === 1 ? "box" : "boxes"} in {households.length}
					{households.length === 1 ? "household" : "households"}
				</b>
				— every new thing kept in {doc.copies} places across {doc.spread}.
			</p>
			<!-- The tutorial is the map's legend: offer it where the map is,
			     not just at the bottom of the page. -->
			<p class="hint">
				Everything below is in those terms —
				<Link to={at("/fed/how")}>How this family works</Link> is the
				tour, if any of them are new.
			</p>
			{#each households as [household, nodes] (household)}
				<h3 class="house" style="--h:{hue_of(household)}">{household}</h3>
				{#each nodes as node (node.name)}
					<details class="node">
						<summary>
							<code>{node.name}</code>
							<span class="tier {node.tier}">{node.tier}</span>
							{#if node.is_me}<span class="hint">this box</span>{/if}
							{#if node.mobile}<span class="hint">mobile</span>{/if}
							{#if !node.mobile && node.weight === 0}
								<span class="hint">draining</span>
							{/if}
							<div style="flex-grow:1" />
							{#if !node.mobile && node.weight !== 0}
								<code class="hint">weight {node.weight}</code>
							{/if}
							{#if node.pins?.length}
								<code class="hint">{plural(node.pins.length, "pin", "pins")}</code>
							{/if}
						</summary>
						<!-- Terse on purpose: the chips above name the states, the
						     tutorial explains them. Nobody rereads a paragraph per box. -->
						<dl>
							<dt>Addresses</dt>
							<dd>
								{#if node.addrs?.length}
									{#each node.addrs as addr}<code>{addr}</code>{/each}
								{:else}
									none
								{/if}
							</dd>
							{#if node.pins?.length}
								<dt>Pins</dt>
								<dd>
									{#each node.pins as p (p.dataset)}
										<div class="row">
											<code>{p.dataset}</code>
											{#if !p.complete}<span class="hint">copying…</span>{/if}
										</div>
									{/each}
								</dd>
							{/if}
							<dt>Key</dt>
							<dd><code class="fingerprint">{node.node_pk}</code></dd>
						</dl>
					</details>
				{/each}
			{/each}
		</div>

		<!-- Exceptions speak; health is silent. -->
		{#if !doc.wired}
			<div class="slice warn">
				<b>No wire.</b> A signed document stays on this box until somebody
				carries it over.
			</div>
		{/if}
		{#if !doc.holds_root}
			<div class="slice warn">
				<b>The root key isn't on this box.</b>
				Plan any ceremony from here — the click that signs happens on
				{all_nodes
					.filter((n) => n.tier === "root")
					.map((n) => n.name)
					.join(", ") || "the box that holds it"}.
			</div>
		{/if}

		<!-- The ceremonies. Each one rewrites the record and signs
		     the next epoch. -->
		<!-- The keeper's pair block. Before the ceremonies: handing a device
		     its key is the first thing a keeper does, and the one that reaches
		     a phone with no app and no account. -->
		<details class="slice">
			<summary>
				<b>Pair a device</b>
				<span class="hint">one link</span>
			</summary>
			{#if pair}
				<div class="pair">
					<p class="hint">
						One string carries the family's root key <b>and</b> every box
						to dial. Scan the square with a camera (the box answers that
						link and prints the same string), or paste it into the app's
						first screen, or `dacru login --family`.
					</p>
					<div class="codes">
						<figure class="code">
							{@html link_qr}
							<figcaption>Scan it, or copy the string below.</figcaption>
						</figure>
					</div>
					<p class="hint">
						A scan gives the family's root key and a box's address —
						reach, not a secret. Whatever scans it still needs an
						account: an invite for someone new, a password for someone
						already here.
					</p>
					<div class="prow">
						<span class="lbl">Link</span>
						<code class="val">{pair.link}</code>
						<button
							class="copy"
							title={copied === "link" && !copied_ok
								? "Couldn't copy — select it by hand"
								: "Copy"}
							on:click={() => copy(pair.link, "link")}
							>{copy_says("link")}</button
						>
					</div>
				</div>
			{/if}
		</details>

		<details class="slice" open={!!waiting}>
			<summary>
				<b>Invite a node</b>
				{#if waiting}<span class="badge">{waiting} waiting</span>{/if}
			</summary>
			<NodeInvites {doc} {refresh} />
		</details>

		<details class="slice">
			<summary><b>Move a pen</b></summary>
			<Flip {doc} {refresh} />
		</details>

		<details class="slice">
			<summary><b>Pins</b> <span class="hint">extra copies</span></summary>
			<Pins {doc} {refresh} />
		</details>

		<details class="slice">
			<summary><b>Hand over the root key</b></summary>
			<RootKey {doc} {refresh} />
		</details>

		<div class="slice plain">
			<dl>
				<dt>Epoch</dt>
				<dd>
					<code>{doc.epoch}</code> — every ceremony above rewrites the
					signed document and signs the next one.
				</dd>
				<dt>This box</dt>
				<dd>
					{#if doc.me}
						<code>{doc.me}</code> — {doc.my_tier}. Every id it mints
						starts with that quint.
					{:else}
						not named in the document — it reads along and owns
						nothing.
					{/if}
				</dd>
				<dt>Root key</dt>
				<dd>
					<code class="fingerprint">{doc.root}</code>
					<br />
					{#if doc.holds_root}
						<b>The root key is here.</b> This box can sign the next epoch.
					{:else}
						The secret half lives elsewhere — signing happens there,
						not here.
					{/if}
				</dd>
				{#if doc.datasets?.length}
					<dt>Pens moved</dt>
					<dd>
						{#each doc.datasets as d (d.dataset)}
							<div class="row">
								<code>{d.dataset}</code> → <code>{d.owner}</code>
								<span class="hint">
									(minted by <code>{d.default_owner || "nobody"}</code>)
								</span>
							</div>
						{/each}
					</dd>
				{/if}
			</dl>
			<p class="hint">
				<Link to={at("/fed/how")}>How this family works</Link> — boxes,
				households, tiers, pens.
			</p>
		</div>
	{/if}

	<!-- **Screens** (`docs/vidni.md` §7.9, §7.13). A one-time act, where the
	     one-time things live: a screen with no session draws six characters, a
	     hand here approves them, and the roster under it is what this hand has
	     admitted — each with its key's short form, when it was admitted, and
	     *Forget*. Admission is the box's (`ends/pair.rs`); this page is the
	     door that used to sit on the cast card, moved off it. -->
	<details class="slice" open>
		<summary>
			<b>Pair a screen</b>
			<span class="hint">
				{screens.length === 0
					? "none yet"
					: plural(screens.length, "screen", "screens")}
			</span>
		</summary>

		{#if screens.length}
			<div class="roster">
				{#each screens as row (row.device)}
					<div class="row" data-fed-screen={row.device}>
						<span class="sname">{row.name}</span>
						<code class="hint">{row.device}</code>
						<div style="flex-grow:1" />
						{#if row.at}
							<span class="hint">
								admitted <PassedSince epoch_seconds={row.at / 1000} /> ago
							</span>
						{/if}
						<button
							class="forget"
							data-fed-forget
							title="Forget this screen — it will ask for a code again"
							disabled={busy}
							on:click={() => forget_screen(row.device)}>Forget</button
						>
					</div>
				{/each}
			</div>
		{:else}
			<p class="hint">No screen has been paired from this hand yet.</p>
		{/if}

		<p class="hint">
			A television with no session draws six characters and a QR. Type the
			six here (or open the link the QR carries) to approve it: the box
			binds the code to that screen's own key, and this hand's signature
			is what admits it. Nothing is typed on the screen.
		</p>
		<div class="pairing">
			<input
				class="code"
				data-fed-pair-input
				bind:value={pair_code}
				on:keydown={pair_key}
				maxlength="9"
				autocapitalize="characters"
				autocomplete="off"
				spellcheck="false"
				aria-label="The six characters on the screen"
				placeholder="Six characters"
			/>
			<button data-fed-pair-approve on:click={approve_screen} disabled={busy}>Approve</button>
		</div>
		{#if pair_said}
			<p class="hint" data-fed-pair-said>{pair_said}</p>
		{/if}
	</details>

	<!-- Which phones this box can ring. A row says *who*, never where: the
	     endpoint a wake dials is a capability URL and rides auth's own home
	     (`slepau/auth/src/push.rs`), so no address reaches this page. -->
	<details class="slice" open={wake_failed}>
		<summary>
			<b>Woken devices</b>
			<span class="hint">
				{#if wake_failed}
					couldn't be read
				{:else if wake}
					{wake.length === 0
						? "none registered"
						: plural(wake.length, "device", "devices")}
				{/if}
			</span>
		</summary>

		{#if wake_failed}
			<p>
				The list of woken devices couldn't be read — that is not the
				same as none being registered.
			</p>
		{:else if wake}
			{#if wake.length === 0}
				<p>
					No device is registered to be woken — a phone registers one
					when it has a UnifiedPush distributor (ntfy or any other)
					installed and the app is opened.
				</p>
			{:else}
				{#each wake as r (r.user + ":" + r.device)}
					<div class="row">
						<code>{r.user}</code>
						<span class="tier {r.role}">{r.role}</span>
						<code class="hint">{r.device}</code>
						<span class="hint">{r.kind}</span>
						<div style="flex-grow:1" />
						<span class="hint">
							enrolled <PassedSince epoch_seconds={r.at} /> ago · seen
							<PassedSince epoch_seconds={r.seen} /> ago
						</span>
					</div>
				{/each}
			{/if}
		{/if}
	</details>
</div>

<style>
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
		max-width: 52em;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	/* **The screens' roster** (§7.9): a name, its key's short form, when it was
	   admitted, and the one act. The row's words may wrap; the Forget stays at
	   the end on its own line when they do, like every other roster here. */
	.roster {
		display: flex;
		flex-flow: column;
		gap: 0.4em;
		margin: 0.4em 0;
	}
	.roster .row {
		padding: 0.3em 0;
		border-top: 1px solid var(--border);
	}
	.roster .sname {
		font-weight: bold;
	}
	.forget {
		font: inherit;
		font-size: 0.8em;
		margin: 0;
		padding: 0.2em 0.6em;
		white-space: nowrap;
	}
	/* the six characters and their one press: the field is the room's own type,
	   sized so a code read across a room is typed without leaning in */
	.pairing {
		display: flex;
		gap: 0.5em;
		align-items: stretch;
		margin: 0.4em 0;
	}
	.pairing .code {
		flex: 1;
		min-width: 0;
		max-width: 16em;
		font-family: ui-monospace, monospace;
		font-size: 1.1em;
		letter-spacing: 0.18em;
		text-transform: uppercase;
	}
	.pairing button {
		font: inherit;
		white-space: nowrap;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
	}
	.fingerprint {
		word-break: break-all;
		font-size: 0.8em;
	}
	/* The keeper's pair block: two squares, then the four things a device
	   needs. Undressed like the other slices — water.css boxes the details. */
	.pair {
		display: flex;
		flex-flow: column;
		gap: 0.4em;
	}
	.codes {
		display: flex;
		flex-wrap: wrap;
		gap: 1em;
		justify-content: center;
		padding: 0.6em 0;
	}
	.code {
		margin: 0;
		text-align: center;
	}
	/* White behind both, so a dark theme can't invert what a camera sees. */
	.code :global(svg) {
		display: block;
		width: 11em;
		height: auto;
		background: #fff;
		padding: 0.5em;
		border-radius: 8px;
	}
	.code figcaption {
		max-width: 12em;
		margin-top: 0.3em;
		font-size: 0.75em;
		opacity: 0.75;
	}
	/* label · value · copy — one row each, so a long link wraps in its column */
	.prow {
		display: grid;
		grid-template-columns: 5em 1fr auto;
		gap: 0.5em;
		align-items: center;
	}
	.prow .lbl {
		color: var(--text-muted);
		font-size: 0.85em;
	}
	.prow .val {
		font-size: 0.8em;
		background: none;
		padding: 0;
		word-break: break-all;
		user-select: all;
	}
	.prow .copy {
		font: inherit;
		font-size: 0.8em;
		margin: 0;
		padding: 0.2em 0.6em;
	}
	.warn {
		border-left: 4px solid var(--tone-warn);
	}
	.vitals {
		margin-top: 0;
	}
	/* The map is the inventory: a house heading, then a row per box that
	   opens into its details. */
	.house {
		font-style: italic;
		font-weight: normal;
		margin: 0.6em 0 0.2em;
		/* The same hue its plot wears on the map — identity, never state. */
		color: oklch(var(--paint-l, 0.55) 0.08 var(--h, 150));
	}
	details.node {
		margin: 0.15em 0 0.15em 0.8em;
	}
	details.node > summary {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
		cursor: pointer;
	}
	details.node > summary::before {
		content: "▸";
		opacity: 0.6;
	}
	details.node[open] > summary::before {
		transform: rotate(90deg);
	}
	details.node[open] {
		margin-bottom: 0.8em;
	}
	details.node > :not(summary) {
		margin-left: 1.2em;
	}
	.badge {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		background: color-mix(in oklab, var(--tone-warn) 40%, transparent);
	}
	.tier {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		background: #8884;
	}
	.tier.member {
		background: color-mix(in oklab, var(--links) 40%, transparent);
	}
	.tier.root {
		background: color-mix(in oklab, var(--tone-warn) 40%, transparent);
	}
	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.3em 1em;
		margin: 0;
	}
	dt {
		font-weight: bold;
		opacity: 0.8;
	}
	dd {
		margin: 0;
	}

</style>
