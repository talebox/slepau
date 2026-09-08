<script>
	import { navigate } from "routing";
	import { BASE, at } from "./base";
	import { user_promise } from "@stores/user";
	import { is_super } from "@utils/standing";
	import Confirm from "@comps/Confirm.svelte";
	import Modal from "@comps/Modal.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { debounce } from "@utils/timeout";
	import { second_to_pretty } from "@utils/utils";
	import { ua_pretty } from "@utils/ua";
	import { actions } from "./store";
	import { notifications } from "/common/stores/notifications";
	import Loading from "@comps/Loading.svelte";
	import InviteLink from "./InviteLink.svelte";
	import { offer_reclaim } from "./reclaim";

	/** A reset link we just minted, secret and all. */
	let reset_link;
	let filter;
	let items, total;
	let selected;
	let done = false;
	// Showing delete confirm
	let show_delete, show_new, show_reset_pass, show_reclaim;

	/** Only a super changes roles; the select below hides otherwise. */
	let am_super = false;
	user_promise.then((u) => (am_super = is_super(u.claims))).catch(() => {});

	/** The one claim auth knows the shape of. */
	const HOME = "home";
	/** The doc's node names, to pick a `home` from. Undefined = freetext. */
	let nodes;
	/** This box's name, so the list can say which one you're standing on. */
	let me;
	// Once for the whole page, not once per user: auth allows 2 requests a
	// second per IP, and a page that asks twice for one header 429s on a slow
	// phone. A box on its own, or a refusal, leaves `nodes` unset and every
	// claim keeps the freetext it has always had.
	actions
		.get_fed()
		.then((v) => v.json())
		.then((v) => {
			if (!v?.federated || !v.nodes?.length) return;
			nodes = v.nodes.map((n) => n.name);
			me = v.me;
		})
		.catch(() => {});

	/// Claim values ride as JSON text: a string claim reads as `"lusab"`,
	/// quotes and all (`UserView`), and is parsed back as JSON on save
	/// (`parse_claims`). The select reads and writes through that, so the
	/// round-trip is the same one the freetext input has.
	function home_of(claims) {
		try {
			const v = JSON.parse(claims[HOME]);
			return typeof v === "string" ? v : "";
		} catch {
			return "";
		}
	}
	/// Empty means *delete the key*: an empty `home` isn't a node name, and
	/// the box refuses one at the write, so "stays local" is the key's absence.
	function set_home(claims, name) {
		if (name) claims[HOME] = JSON.stringify(name);
		else delete claims[HOME];
		return claims;
	}
	/// The names to offer, keeping whatever this member already carries — a
	/// name the doc no longer lists is still their home, and a list that
	/// dropped it would rewrite it behind the admin's back.
	function home_options(list, current) {
		return current && !list.includes(current) ? [...list, current] : list;
	}
	/// Every claim but the one the select owns. `list` is a parameter so the
	/// loop re-renders when the doc finally arrives.
	function other_claims(claims, list) {
		return Object.entries(claims).filter(([k]) => !(list && k === HOME));
	}

	function refresh(more = false) {
		const after = more ? items[items.length - 1]?.user : undefined;
		return actions
			.get_users({ any: filter, after })
			.then((v) => v.json())
			.then((v) => {
				if (after) {
					// Append
					items = [...items, ...v.items];
				} else {
					// Reset
					items = v.items;
				}
				total = v.total;
				done = !(items.length < total);
				// A page that came back empty is the end of the list, whatever
				// `total` says — otherwise the watcher below asks again the moment
				// the hint re-renders, forever.
				if (after && !v.items.length) done = true;
			})
			.catch(notifications.addError);
	}
	function reset() {
		refresh().then(() => notifications.add("Changes reset."));
	}
	function on_reset_pass_confirm(yes) {
		if (yes && selected) {
			const [username, pass] = selected;
			actions
				.mod_user(username, { pass })
				.then(() => refresh())
				.then(() => {
					notifications.add(`Password set for ${username}.`);
					show_reset_pass = false;
					selected = undefined;
				})
				.catch(notifications.addError);
		} else {
			show_reset_pass = false;
			selected = undefined;
		}
	}
	function on_new_confirm(yes) {
		let username = selected[0];
		if (yes && selected) {
			actions
				.new_user(selected)
				.then(() => refresh())
				.then(() => {
					notifications.add(`${username} created.`);
					show_new = false;
					selected = undefined;
				})
				.catch((e) => {
					// The box keeps no list of the departed; this refusal is how a
					// super learns the name is one, so the hand-over follows it —
					// same name, same password, one more question (reclaim.js).
					if (offer_reclaim(e, am_super)) {
						show_new = false;
						show_reclaim = true;
					} else notifications.addError(e);
				});
		} else {
			show_new = false;
			selected = undefined;
		}
	}
	/// Hands a departed name to its next holder — the new record starts
	/// with this password and the old holder's revocation watermark.
	function on_reclaim_confirm(yes) {
		if (yes && selected) {
			const [username, pass] = selected;
			actions
				.reclaim_name(username, pass)
				.then(() => refresh())
				.then(() => {
					notifications.add(`${username} handed over.`);
					show_reclaim = false;
					selected = undefined;
				})
				.catch(notifications.addError);
		} else {
			show_reclaim = false;
			selected = undefined;
		}
	}
	function on_delete_confirm(yes) {
		let username = selected.user;
		if (yes && selected) {
			actions
				.del_user(selected.user)
				.then(() => refresh())
				.then(() => notifications.add(`${username} deleted.`))
				.catch(notifications.addError);
		}
		show_delete = false;
		selected = undefined;
	}
	function on_save(user) {
		actions
			.mod_user(user.user, user)
			.then(() => refresh())
			.then(() => notifications.add(`${user.user} saved.`))
			.catch(notifications.addError);
	}

	$: {
		if (!filter) refresh();
		debounce(filter ? refresh : () => {}, 1000);
	}
	function new_user() {
		selected = ["", ""];
		show_new = true;
	}
	function reset_pass(username) {
		selected = [username, ""];
		show_reset_pass = true;
	}
	/// The help desk that never learns the password: a one-use link the
	/// member opens to pick their own.
	function reset_link_for(username) {
		actions
			.new_invite({ user: username, kind: "reset" })
			.then((v) => v.json())
			.then((v) => (reset_link = v))
			.catch(notifications.addError);
	}
	function revoke(username) {
		actions
			.revoke_user(username)
			.then(() => refresh())
			.then(() => notifications.add(`${username}'s tokens refused.`))
			.catch(notifications.addError);
	}

	let fetching_more;
	function more() {
		if (done || fetching_more) return;
		fetching_more = true;
		refresh(true).then(() => (fetching_more = false));
	}
	/**
	 * The end of the list, watched — reaching it fetches the next page.
	 *
	 * Not `window.scrollY` against `document.body.scrollHeight`, which is what
	 * this was: inside the shell the window never scrolls. The body is
	 * `overflow: hidden` and the document column (`.doc`) is the scroller, so
	 * that test was never true and a site with more than one page of members
	 * could not be paged through at all. An observer doesn't need to know who
	 * scrolls it — it answers "is this on screen", which is the actual question,
	 * and it keeps answering it through the shell, the app's own door, and any
	 * scroller either of them grows later.
	 */
	function watch_end(node) {
		if (!globalThis.IntersectionObserver) return;
		const io = new IntersectionObserver(([e]) => {
			if (e.isIntersecting) more();
		});
		io.observe(node);
		return { destroy: () => io.disconnect() };
	}
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md.
     The heading narrows from the left, so the floated button stays put. -->
<h1 class="notch-clear">
	People
	<button
		class="icon"
		title="Invite links"
		style="float:right;width:1.6em;height:1.6em;padding:.2em"
		on:click={() => navigate(at(`/invites`))}
	>
		<svg fill="currentColor" viewBox="0 0 16 16">
			<path
				d="M4.715 6.542 3.343 7.914a3 3 0 1 0 4.243 4.243l1.828-1.829A3 3 0 0 0 8.586 5.5L8 6.086a1.002 1.002 0 0 0-.154.199 2 2 0 0 1 .861 3.337L6.88 11.45a2 2 0 1 1-2.83-2.83l.793-.792a4.018 4.018 0 0 1-.128-1.287z"
			/>
			<path
				d="M6.586 4.672A3 3 0 0 0 7.414 9.5l.775-.776a2 2 0 0 1-.896-3.346L9.12 3.55a2 2 0 1 1 2.83 2.83l-.793.792c.112.42.155.855.128 1.287l1.372-1.372a3 3 0 1 0-4.243-4.243L6.586 4.672z"
			/>
		</svg>
	</button>
</h1>
<div class="container">
	<div style="display:flex;align-items:center;" class="fw">
		<input
			class="search"
			style="background:var(--background);border-radius:6px;padding:8px;padding-inline:12px;margin:0;flex-grow:3"
			placeholder="🔍 Search user names..."
			bind:value={filter}
		/>
		<div style="flex-grow:1;text-align:right">
			<code>{items?.length || 0} / {total || 0}</code>
		</div>
	</div>
	<button
		class="new icon"
		style:outline={items?.length === 0
			? "2px dashed #888F"
			: "2px dashed #888A"}
		on:click={new_user}
		><svg fill="currentColor" viewBox="0 0 16 16">
			<path
				fill-rule="evenodd"
				d="M8 2a.5.5 0 0 1 .5.5v5h5a.5.5 0 0 1 0 1h-5v5a.5.5 0 0 1-1 0v-5h-5a.5.5 0 0 1 0-1h5v-5A.5.5 0 0 1 8 2Z"
			/>
		</svg></button
	>

	<div class="slices">
		{#if items}
			{#each items as user (user.user)}
				<details class="slice">
					<summary>
						<code>{user.user}</code>
						{#if user.role !== "member"}
							<span class="badge role">{user.role}</span>
						{/if}
						<div style="flex-grow:1" />

						<code>{Object.entries(user.claims).length} claims</code>
						<span
							class="badge"
							class:ok={user.active}
							class:bad={!user.active}
						>
							{user.active ? "active" : "disabled"}
						</span>
						<button
							class="icon delete"
							title="Delete user"
							on:click={() => {
								selected = user;
								show_delete = true;
							}}
						>
							<svg fill="currentColor" viewBox="0 0 16 16">
								<path
									d="M2.037 3.225A.703.703 0 0 1 2 3c0-1.105 2.686-2 6-2s6 .895 6 2a.702.702 0 0 1-.037.225l-1.684 10.104A2 2 0 0 1 10.305 15H5.694a2 2 0 0 1-1.973-1.671L2.037 3.225zm9.89-.69C10.966 2.214 9.578 2 8 2c-1.58 0-2.968.215-3.926.534-.477.16-.795.327-.975.466.18.14.498.307.975.466C5.032 3.786 6.42 4 8 4s2.967-.215 3.926-.534c.477-.16.795-.327.975-.466-.18-.14-.498-.307-.975-.466z"
								/>
							</svg>
						</button>
					</summary>
					<details>
						<summary
							>Active:
							{#if user.active}
								<b style="color:var(--tone-ok)">yes</b>
							{:else}
								<b style="color:var(--tone-bad)">no</b>
							{/if}
						</summary>

						<p>
							This user <b>{user.active ? "can" : "can't"}</b> sign in.
						</p>
						<p>
							Disabling stops <b>new</b> sign-ins. Tokens already handed
							out keep working until they expire, unless you revoke
							them below.
						</p>
						<button
							style:color={user.active
								? "var(--tone-bad)"
								: "var(--tone-ok)"}
							on:click={() => (user.active = !user.active)}
							>{user.active ? "Disable" : "Enable"}</button
						>
						<p class="hint">Takes effect when you Save below.</p>
					</details>

					<details>
						<summary>Role: <code><b>{user.role}</b></code></summary>
						<p>
							A <b>member</b> uses the apps. An <b>admin</b> runs the
							people — the roster, invites, reset links. A
							<b>super</b> has the box: its boxes, its keys, its
							settings, its activity log, and who is an admin. One
							record either way: promoting someone keeps their
							password, their things, their devices.
						</p>
						{#if am_super}
							<select class="border" bind:value={user.role}>
								{#each ["member", "admin", "super"] as role}
									<option value={role}>{role}</option>
								{/each}
							</select>
							<p class="hint">
								Takes effect when you Save below. Stepping someone down
								signs them out everywhere — and there's always at least
								one active super.
							</p>
						{:else}
							<p class="hint">Only a super changes roles.</p>
						{/if}
					</details>

					<details>
						<summary>
							Sessions: <code>{user.sessions?.length ?? 0}</code>
						</summary>
						<p>
							Tokens auth handed out that <b>would still verify</b>.
							Not a device list: a token is a signed string, so a
							browser that threw its cookie away still shows here
							until the token expires on its own.
						</p>
						{#each user.sessions || [] as session}
							<div class="session">
								<code>{session.ip}</code>
								<span title={session.device}>
									{#if session.device}{ua_pretty(session.device)},{/if}
									signed in <PassedSince
										epoch_seconds={session.at}
									/> ago, expires in
									{second_to_pretty(
										Math.max(
											session.exp - Date.now() / 1000,
											0,
										),
									)}
								</span>
							</div>
						{:else}
							<div>No outstanding tokens.</div>
						{/each}

						<p>
							Revoking marks <b>now</b> as the watermark for the name
							<code>{user.user}</code>: every token issued up to this
							second is refused the next time it's presented,
							<b>everywhere</b> — not just this app. Nothing is pushed
							to the browser — it keeps a cookie that has stopped
							working, and the member signs in again.
						</p>
						{#if user.revoked_at}
							<p>
								Last revoked <PassedSince
									epoch_seconds={user.revoked_at}
								/> ago.
							</p>
						{/if}
						<button class="bad" on:click={() => revoke(user.user)}
							>Revoke sessions</button
						>
					</details>

					<details>
						<summary>
							Claims: <code
								>{Object.entries(user.claims).length}</code
							>
						</summary>
						<p>
							The claims this user carries. Values are parsed as
							JSON, so lists and objects work:
							<code>groups: ["expert", "founder"]</code>.
							<code>user</code> and <code>role</code> are ours and
							get overwritten.
						</p>
						<p>
							<code>home</code> names the box this member's new ids
							belong to — not where they're made. Their phone still
							writes offline and invents its own ids; home is who
							checks them when they finally arrive.
							{#if !nodes}
								It's one node name, one proquint like
								<code>"lusab"</code>. Leave it empty and everything
								stays local, which is right until there are two
								boxes.
							{/if}
						</p>
						<!-- Always here, not only once the claim exists: giving
							someone a home shouldn't start with typing the key. -->
						{#if nodes}
							<div
								style="display:flex;gap:1em;align-items:center"
							>
								<span
									><code
										style="width: 10em;display:inline-block"
										>home</code
									>:</span
								>
								<select
									class="border"
									value={home_of(user.claims)}
									on:change={(e) =>
										(user.claims = set_home(
											user.claims,
											e.target.value,
										))}
								>
									<option value="">empty — stays local</option>
									{#each home_options(nodes, home_of(user.claims)) as name}
										<option value={name}
											>{name}{name === me
												? " — this box"
												: ""}</option
										>
									{/each}
								</select>
							</div>
						{/if}
						{#each other_claims(user.claims, nodes) as [k, v], i}
							<div
								style="display:flex;gap:1em;align-items:center"
							>
								<span
									><code
										style="width: 10em;display:inline-block"
										>{k}</code
									>:</span
								>
								<input
									class="border"
									bind:value={user.claims[k]}
									placeholder="value"
								/>
								<button
									class="icon delete"
									on:click={() => {
										delete user.claims[k];
										user.claims = user.claims;
									}}
								>
									<svg
										fill="currentColor"
										viewBox="0 0 16 16"
									>
										<path
											d="M2.037 3.225A.703.703 0 0 1 2 3c0-1.105 2.686-2 6-2s6 .895 6 2a.702.702 0 0 1-.037.225l-1.684 10.104A2 2 0 0 1 10.305 15H5.694a2 2 0 0 1-1.973-1.671L2.037 3.225zm9.89-.69C10.966 2.214 9.578 2 8 2c-1.58 0-2.968.215-3.926.534-.477.16-.795.327-.975.466.18.14.498.307.975.466C5.032 3.786 6.42 4 8 4s2.967-.215 3.926-.534c.477-.16.795-.327.975-.466-.18-.14-.498-.307-.975-.466z"
										/>
									</svg>
								</button>
							</div>
						{/each}
						<input
							style="border: 1px dashed grey;margin-top:.5em"
							on:blur={(e) => {
								if (!e.target.value) return;
								// The select above owns `home`; an empty one
								// added here would be refused at the save.
								if (nodes && e.target.value === HOME) {
									e.target.value = "";
									return;
								}
								if (
									typeof user.claims[e.target.value] !==
									"undefined"
								)
									return;
								user.claims[e.target.value] = "";
								user.claims = user.claims;
								e.target.value = "";
							}}
							placeholder="key"
						/>
					</details>

					<div style="margin:auto;width:max-content">
						<button
							class="good"
							title="One-use link, they pick the password"
							on:click={() => reset_link_for(user.user)}
							>Reset link 🔗</button
						>
						<button
							class="bad"
							title="You type it, so you know it"
							on:click={() => reset_pass(user.user)}
							>Set password 🔑</button
						>
						<button class="bad" on:click={reset}>Reset changes</button>
						<button class="good" on:click={() => on_save(user)}
							>Save</button
						>
					</div>
				</details>
			{/each}
		{/if}
		{#if items?.length === 0}
			<div>Nobody yet.</div>
		{/if}
	</div>

	{#if !done}
		{#if fetching_more}
			<div class="scroll-hint">
				<Loading size="48px" />
			</div>
		{:else}
			<div class="scroll-hint" use:watch_end>Scroll for more 👇</div>
		{/if}
	{/if}
</div>

{#if show_delete}
	<Confirm action={on_delete_confirm} inverted>
		<h2 style="text-align: center;">
			Delete user "{selected.user}"?
		</h2>
		<p class="hint" style="max-width:24em;text-align:center">
			Their things keep the name, and nobody gets it next unless a super
			hands it over.
		</p>
	</Confirm>
{/if}
{#if show_reset_pass}
	<Confirm action={on_reset_pass_confirm}>
		<h2 style="text-align: center;">
			Set password for "{selected[0]}"?
		</h2>
		<p style="max-width:24em">
			You'll know this password, and so will they. Prefer
			<b>Reset link</b> — a one-use link they open to pick their own.
		</p>
		<label>
			Password:
			<input type="password" autocomplete="off" bind:value={selected[1]} />
		</label>
	</Confirm>
{/if}
{#if reset_link}
	<Modal on_close={() => (reset_link = undefined)}>
		<InviteLink invite={reset_link} />
		<div style="text-align:center;margin-top:1em">
			<button on:click={() => (reset_link = undefined)}>Done</button>
		</div>
	</Modal>
{/if}
{#if show_new}
	<Confirm action={on_new_confirm}>
		<h2 style="text-align: center;">New user</h2>
		<label>
			Username:
			<input bind:value={selected[0]} />
		</label>
		<label>
			Password:
			<input type="password" bind:value={selected[1]} />
		</label>
	</Confirm>
{/if}
{#if show_reclaim}
	<Confirm action={on_reclaim_confirm} inverted>
		<h2 style="text-align: center;">Hand "{selected[0]}" over?</h2>
		<p style="max-width:24em">
			Somebody who left held this name, and their things still carry it.
			The new <code>{selected[0]}</code> inherits the old one's tale —
			notes, photos, their lines in the log. The old one's sign-ins stay
			refused.
		</p>
		<label>
			Password:
			<input type="password" autocomplete="off" bind:value={selected[1]} />
		</label>
		<p class="hint" style="max-width:24em">
			You'll know this password, and so will they. Mint a <b>Reset link</b>
			after if they should pick their own.
		</p>
	</Confirm>
{/if}

<style>
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	/* A word, not a dot: the summary says the state instead of coding it. */
	.badge {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		background: #8884;
	}
	.badge.ok {
		background: color-mix(in oklch, var(--tone-ok) 25%, transparent);
	}
	.badge.role {
		background: color-mix(in oklab, var(--links) 35%, transparent);
	}
	.badge.bad {
		background: color-mix(in oklch, var(--tone-bad) 25%, transparent);
	}
	.session {
		display: flex;
		gap: 1em;
		align-items: center;
		flex-wrap: wrap;
		font-size: 0.9em;
	}
	.scroll-hint {
		margin-block: 1em;
		padding-block: 20vh;
		padding-top: 0em;
		margin: auto;
		text-align: center;
		font-size: 1.4em;
		font-weight: bold;
		/* height: 30vh; */
	}
	button.icon {
		width: 2.4em;
		height: 2.4em;
		padding: 0.5em 0.5em;
		background: transparent;
		border-radius: 12px;
		margin: 0;
		/* outline: 2px dashed #8888; */
	}
	button.icon.new {
		width: 2.8em;
		height: 2.8em;
	}
	button.icon.new:hover {
		background: color-mix(in oklch, var(--tone-ok) 45%, transparent);
	}
	button.icon.delete:hover {
		background: color-mix(in oklch, var(--tone-bad) 45%, transparent);
	}
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
		align-items: center;
	}
</style>
