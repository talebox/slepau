<script>
	/**
	 * Your account — the self-service door every member reaches from the
	 * identity card's "Settings", regardless of which island they're in.
	 *
	 * What lives here is who you are to the *system*, not to any one island:
	 * your profile photo and your birthdate. Both are auth-owned claims (they
	 * ride the token, so they follow you across devices), and both are PATCHed
	 * through `/auth/user` via the `ClaimPatch` whitelist.
	 *
	 * Not behind the admin gate: this is yours, not the panel's. The panel
	 * (`AdminPanel.svelte`) is the admin-only sibling; this is the one every
	 * logged-in member may open — **and only a member**, which it now says for
	 * itself. Deliberately open to everyone with a session, accidentally open
	 * to ghosts, until `Gate` (docs/ui/auth.md, the access matrix).
	 *
	 * It is also the non-admin's front desk. Until now only an admin could see
	 * or refuse a member's outstanding tokens, which left everybody else with
	 * no answer at all to "my phone is gone" — so **your sessions** and one
	 * *Sign out everywhere* live here, self-scoped: no name in the request, so
	 * it can only ever be about you.
	 *
	 * What used to be chunk's `Settings.svelte` broke into three fates
	 * (docs/ui/plan.md, "Cross-cutting chores"): photo + birthday moved here
	 * (auth-owned); the device-local view knobs (zoom, preview, details) stayed
	 * in chunk's `local_settings$`, toggled in-situ; experimental_features,
	 * lojban and the location setting were removed.
	 *
	 * **Your data** is the exit hatch's self-service half — the home strip
	 * moved here, where the rest of what is yours already lives
	 * (docs/ui/chrome.md, "Relocations").
	 *
	 * **The families this install holds** live here too — the list, the one
	 * you're in tagged `here`, a tap on another to move the whole app there,
	 * and "Add a family" (a key, so it leaves the SPA for the shell's own
	 * screen) — with the one line saying which road reaches this box. The
	 * first rode the identity card, the second a strip on home; the card is
	 * identity, and both facts are the account's (docs/family_client.md,
	 * "Multi-family"; docs/ui/chrome.md, "Relocations").
	 *
	 * The **system strip** at the bottom is the device's row of the same page:
	 * which family home is (its spoken name, and the box carrying it —
	 * `family_get`), and, inside the app, the build you run, a "Check for
	 * updates" that shares the home strip's comparison (`@utils/updates`),
	 * and "Change family" — a real page load out to the shell's screen
	 * (`/#change-node`), the one place that can add a family. Sign out
	 * (this device) lives here too.
	 */
	import { user_claims, user_promise, user_assert_logged_in } from "@stores/user";
	import { standing } from "@utils/standing";
	import { notifications } from "/common/stores/notifications";
	import { fetchE, fetchJson } from "@utils/network";
	import Confirm from "@comps/Confirm.svelte";
	import Gate from "@comps/Gate.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import UserImg from "@comps/UserImg.svelte";
	import { login, logout, second_to_pretty } from "@utils/utils";
	import { ua_pretty } from "@utils/ua";
	import { in_app, app_info, families, family_info, switch_family } from "@stores/bridge";
	import { share_origin } from "@utils/origin";
	import { my_addrs, reach_line } from "@utils/reach";
	import { app_href } from "@stores/registry";
	import { check_update, linux_desktop, pacman_snippet } from "@utils/updates";
	import { actions, refusal } from "./store";
	import { bytes_to_pretty } from "@utils/utils";
	import Claims from "./Claims.svelte";
	import { is_set, summary } from "./claims.js";
	import { parseDate } from "chrono-node";
	import { shown, turn_off, turn_on } from "@stores/alerts";
	import { background$, turn as turn_background } from "@stores/background";
	import { pose$, touch$, word$, browser_pose, turn as turn_pose } from "@stores/pose";

	/** The browser row's state: the word this browser kept, mapped by the store's
	 *  one browser rule (the app's row draws the resolved `$pose$` instead). */
	$: kept = browser_pose($word$);

	/**
	 * **Chat alerts** (`@stores/alerts`): tavla's tab can bubble a
	 * message while it is hidden, and this is the one deliberate ask for it. It
	 * is a **device** fact, not an account one — the browser owns the permission
	 * (one answer per origin, and the shell serves every island from one), so
	 * the switch reads the real permission and says a denial rather than
	 * pretending. `turn_on` waits for this hand's tap, so nothing is asked on
	 * load; in the app there is no tab voice at all (`notify.rs` is the voice),
	 * so the strip does not stand.
	 */
	let alerts = in_app ? "unsupported" : shown();
	async function toggle_alerts() {
		alerts = alerts === "on" ? turn_off() : await turn_on();
	}

	let photoInput;
	// `user_claims` is filled in by the `/auth/user` fetch, which lands *after*
	// this script runs — reading the object here catches it empty on a fresh
	// load. The promise is the moment it has an answer, and reassigning is
	// what Svelte can see.
	let claims = user_claims;
	let birthday = user_claims.birthday ?? "";
	user_promise.then((v) => {
		claims = { ...v.claims };
		birthday = claims.birthday ?? birthday;
	});
	/** Your own outstanding tokens, and when you last refused them all. */
	let mine;
	/**
	 * **What you get, read-only** (docs/auth_super.md, §11) — your own row of
	 * the same table an admin turns on your record.
	 *
	 * The table rides the answers a screen already asks for rather than a
	 * door of its own (auth answers 2/s per IP), and the three doors it rides
	 * today are all an admin's: `/auth/users`, `/auth/invites`,
	 * `/auth/settings`. **A member reaches none of them**, so this reads it
	 * off their own sessions answer, where a `WithClaims::of` in
	 * `ends::user_sessions` would put it — and stays quiet until it's there,
	 * rather than hardcoding the claim names this component exists not to
	 * know.
	 */
	let shape = [];
	// Only the allowances, and only the ones somebody actually turned: your
	// photo and your birthtime have their own controls on this page, and the
	// table says those sentences to an *admin* reading your record.
	$: mine_claims = (shape ?? []).filter(
		(c) => c.who === "admin" && is_set(claims, c.name)
	);
	/** True when the box says it has never heard of the name on this cookie. */
	let stale;
	/**
	 * The household's defaults and the box's own ceiling, off the same answer
	 * the table rides (`auth::claims::WithClaims`) — so this receipt can say
	 * `everyone gets this` where a value is the household's, and a tool the box
	 * has off draws off rather than offering a promise nothing keeps.
	 */
	let everyone = {};
	let ceiling = {};
	let signing_out;

	function sessions() {
		actions
			.get_sessions()
			.then((v) => v.json())
			.then((v) => {
				mine = v;
				shape = v.claims_shape ?? shape;
				everyone = v.claims_everyone ?? {};
				ceiling = v.claims_ceiling ?? {};
			})
			// Quiet: a member who can't read this can still change their photo,
			// and a red banner about a strip that isn't there teaches nothing.
			// The one failure worth a word is a box that doesn't know the name
			// on this cookie (a wiped or restored box answers `403 NotFound`):
			// every write on this page will refuse too, and the only cure is
			// the way out — which is why that button can never live in here.
			.catch((e) => {
				mine = undefined;
				shape = [];
				stale = String(e).startsWith("403");
			});
	}

	function sign_out_everywhere(yes) {
		signing_out = false;
		if (!yes) return;
		actions
			.revoke_self()
			.then(() => {
				notifications.add("Signed out everywhere. Sign in again to come back.");
				// The cookie in this browser is one of the ones just refused, so
				// there is nothing left to render here. Go to the threshold.
				login();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	sessions();

	function photoUpload() {
		if (!photoInput.files.length) return;
		const file = photoInput.files[0];
		fetchE("/kurji/kurji", { method: "POST", body: file })
			.then((r) => r.json())
			.then((media) =>
				fetchJson("/auth/user", {
					method: "PATCH",
					body: { photo: media.id },
				})
			)
			.then(() => notifications.add("Profile photo updated — visible on re-login."));
	}

	function saveBirthday() {
		fetchJson("/auth/user", {
			method: "PATCH",
			body: { birthday },
		}).then(() =>
			notifications.add("Birthtime saved, visible on relogin")
		);
	}

	// ── your system ──
	// Home is the family's: its spoken name and the box it stands on, both out
	// of the record the shell booted (`family_get`) — never an address typed
	// anywhere. In a browser there is no family, so home is the page's own
	// origin, which is all a link can promise there. The bridge answers async
	// at boot, so re-read what it cached once it has.
	let home = share_origin();
	/** The family this shell is in; undefined in a browser or an older shell. */
	let family;
	/** The box the record put the core on — the host, for reading. */
	let box = "";
	/** `{version, target}` in-app; stays undefined in a browser or an older shell. */
	let info;
	if (in_app) {
		family_info().then((v) => {
			family = v;
			if (v?.at) {
				try {
					box = new URL(v.at).host;
				} catch {}
			}
			home = share_origin();
		});
		app_info().then((v) => {
			info = v;
			home = share_origin();
		});
	}

	let checking = false;
	/** The button's last answer: `null` = couldn't ask, else `check_update`'s. */
	let checked;
	function check_updates() {
		checking = true;
		check_update()
			.then((u) => (checked = u ?? null))
			.finally(() => (checking = false));
	}

	// ── the families this install holds ───────────────────────────────────
	// These rode the identity card, which is mounted on every island's chrome;
	// the list is account-level, like Settings and Sign out, so it lives here
	// now (docs/family_client.md, "Multi-family"). A browser holds none: the
	// bridge answers [], the section stays away, and nothing here invents a
	// family.
	let held = [];
	let switching = null;
	let switch_error = "";
	if (in_app)
		families().then(
			(v) => (held = v),
			() => {}
		);
	/**
	 * Move to another family this install holds. A real page load on success,
	 * not a swap: every island re-mounts against the new family's journal,
	 * token and caches, and no router ever learns a second family exists.
	 * A refusal is the core's sentence, verbatim — and the page stays put.
	 */
	function switch_to(root) {
		if (switching) return;
		switching = root;
		switch_error = "";
		switch_family(root).then(
			() => (location.href = "/app"),
			(reason) => {
				switching = null;
				switch_error = String(reason);
			}
		);
	}

	// ── which road reaches this box ───────────────────────────────────────
	// The record's own node row, out of the same door home's strip read it
	// (`/auth/fed`): `my_addrs` takes this box's row and `reach_line` says what
	// its addresses mean (`@utils/reach`) — never the hostname this page is
	// served on (`@utils/hosts` answers a different question). Silent when the
	// box won't answer, like every strip here.
	let doc;
	actions
		.get_fed()
		.then((r) => r.json())
		.then((v) => (doc = v))
		.catch(() => {});
</script>

<Gate assert={user_assert_logged_in} what="This is a member's room.">
	<div class="page">
		<!-- No `.notch-clear` here: this page centers its heading in a column
		     narrower than the gear will ever reach, and a left margin on a
		     centered flex item only half-moves it (docs/ui/chrome.md). -->
		<h1>Yourself</h1>

		<!-- The photo is the control: click to change it. The + always sits
		     on it — that badge *is* the caption, so there's no second button.
		     Centered, outside the strips: the face sits above its concerns,
		     name and tag beneath it. -->
		<div class="who">
			<button
				class="photo-btn"
				on:click={() => photoInput?.click()}
				title={claims.photo ? "Change photo" : "Add a photo"}
			>
				<UserImg size={96} />
				<span class="add">+</span>
			</button>
			<code class="name">{claims.user}</code>
			{#if standing(claims) !== "member"}<span class="tag"
					>{standing(claims)}</span
				>{/if}
			<input
				bind:this={photoInput}
				on:change={photoUpload}
				type="file"
				accept="image/*"
				style="display:none;"
			/>
		</div>

		<!-- Same strips as the home island (Home.svelte's `.strip`): each
		     concern gets its own panel and its own air, and every value+action
		     pair is one left/right row — the sessions' rhythm, everywhere. -->
		<section class="strip fc">
			<h2>Your birthtime</h2>
			<!-- The placeholder shows the format, the Parsed row answers live —
			     the caption only says why it's here. -->
			<p class="hint">If you wanna set it</p>
			<input
				class="fw border"
				placeholder="june 20th of 1995 at 2am"
				bind:value={birthday}
			/>
			<div class="row">
				{#if !!parseDate(birthday)}
				<span class="parsed">Parsed: {parseDate(birthday)}</span>
				{/if}
				<button on:click={saveBirthday}>Save birthtime</button>
			</div>
		</section>

		<!-- What an admin turned on your record, said back to you and nothing
		     more: this is a receipt, not a control (docs/auth_super.md, §11).
		     Silent when the table hasn't reached this door yet — see `shape`. -->
		{#if shape.length}
			<section class="strip fc">
				<h2>What you get</h2>
				<p class="hint">
					{summary(shape, claims, {
						bytes: bytes_to_pretty,
						you: true,
					})}
				</p>
				<Claims
					shape={mine_claims}
					{claims}
					readonly
					defaults={everyone}
					{ceiling}
				/>
			</section>
		{/if}

		<!-- Your own front desk. Silent when the box won't answer — the strip
		     isn't there, and nothing anywhere says "sign in to see more". -->
		{#if mine}
			<section class="strip fc">
				<h2>Your sessions</h2>
				<p
					class="hint"
					title="Not a device list: a signed-out browser still shows until its sign-in runs out on its own."
				>
					Sign-ins that would still work.
				</p>
				<div class="sessions">
					{#each mine.sessions as session}
						<div class="session">
							<code>{session.ip}</code>
							<span title={session.device}>
								{#if session.device}{ua_pretty(session.device)} —{/if}
								<PassedSince epoch_seconds={session.at} /> ago, runs out in
								{second_to_pretty(
									Math.max(session.exp - Date.now() / 1000, 0),
								)}
							</span>
						</div>
					{:else}
						<div class="hint">Only this one.</div>
					{/each}
				</div>
				<div class="row">
					<span class="parsed">
						{#if mine.revoked_at}
							You signed out everywhere
							<PassedSince epoch_seconds={mine.revoked_at} /> ago.
						{/if}
					</span>
					<button class="bad" on:click={() => (signing_out = true)}>
						Sign out everywhere
					</button>
				</div>
			</section>
		{/if}

		<!-- The exit hatch, the member's own half of it (`docs/talebox_recovery.md`):
		     everything you wrote, materialized to one file,
		     scoped to your read rights, no admin involved.

		     It used to be a strip on home, and the sentence that put it there
		     was "the exit hatch is a right, one tap from home". The *right* is
		     discoverability; "one tap" was only its expression — and this is
		     the room the identity card's Settings already points at, where
		     the rest of what is yours lives (docs/ui/chrome.md, "Relocations").

		     `download` is honoured in the path shape and ignored cross-origin
		     (the subdomain shape), where the browser shows the JSON instead.
		     Either way the bytes are yours. `app_href` is what lets a chunk
		     endpoint be linked from an auth page at all. -->
		<section class="strip fc">
			<h2>Your data</h2>
			<p class="hint">Everything you wrote, as one file.</p>
			<div class="row">
				<a
					class="btn"
					href={app_href("chunk", "/export")}
					download="talebox-export.json"
				>
					Download my data
				</a>
			</div>
		</section>

		<!-- The families this install holds. One of them is just "here"; a tap
		     on another moves the whole app there (a real page load, never a
		     route). "Add a family" is a key, never a server, so it leaves the
		     SPA for the shell's own screen — the same door `#change-node` has
		     always been. In a browser the bridge answers [] and the strip is
		     simply not there. -->
		{#if held.length}
			<section class="strip fc">
				<h2>Your families</h2>
				<p class="hint">
					The families this install carries. Tap another to move there.
				</p>
				<div class="families">
					{#each held as f (f.root)}
						<button
							class="fam"
							class:here={f.active}
							disabled={f.active || !!switching}
							title={f.active ? "The family you're in" : `Switch to ${f.name}`}
							on:click={() => switch_to(f.root)}
						>
							<code>{f.name}</code>
							{#if f.active}<span class="tag">here</span>{/if}
							{#if switching === f.root}<span class="tag"
									>switching…</span
								>{/if}
						</button>
					{/each}
					<a class="fam add" href="/#change-node">Add a family</a>
				</div>
				{#if switch_error}<p class="hint err">{switch_error}</p>{/if}
			</section>
		{/if}

		<!-- Which road reaches this box: one line, read from the record's own
		     node row (`@utils/reach`). It was a strip on home; it is a fact
		     about the box, so it belongs where the box does. -->
		{#if doc}
			<section class="strip fc">
				<h2>This box</h2>
				<p class="hint">{reach_line(my_addrs(doc))}</p>
			</section>
		{/if}

		<!-- **Chat alerts** (`@stores/alerts`): the switch that lets
		     tavla's tab bubble a hidden chat, asked once and remembered on this
		     device. The browser owns the permission, so the switch reads it and a
		     denial is said; only a browser has one — in the app tavla's voice is
		     `notify.rs`, and this tab's voice is not built there. -->
		{#if !in_app}
			<section class="strip fc">
				<h2>Chat alerts</h2>
				<p class="hint">
					{#if alerts === "unsupported"}
						This browser can't show alerts.
					{:else if alerts === "denied"}
						Your browser is blocking alerts for this house — turn them back on in its own
						settings.
					{:else}
						A bubble from tavla when a chat has a new message and this tab is hidden.
					{/if}
				</p>
				<div class="row">
					<span>{alerts === "on" ? "Alerts are on" : "Alerts are off"}</span>
					<button
						role="switch"
						aria-checked={alerts === "on"}
						disabled={alerts === "unsupported" || alerts === "denied"}
						on:click={toggle_alerts}
					>{alerts === "on" ? "On" : "Off"}</button>
				</div>
			</section>
		{/if}

		<!-- **Background sound** (`@stores/background`): whether *this device*
		     keeps the family's one media element playing while the page is hidden —
		     a device fact, not an account one (a browser holds the tab, a phone
		     holds the app, and the same person's other phone keeps its own word).
		     Not `in_app`-gated: a webview has a hidden state too. ON by default, so
		     nobody's session changes until they say so; where it is off,
		     `@stores/sound` pauses on the way out and keeps the position. -->
		<section class="strip fc">
			<h2>Background sound</h2>
			<p class="hint">
				{#if $background$}
					Audio keeps playing when you switch away from this tab or put the app in the
					background. This is this device's word — another phone keeps its own.
				{:else}
					Audio pauses when you switch away from this tab or put the app in the
					background, keeping its place for one tap. This device only.
				{/if}
			</p>
			<div class="row">
				<span>{$background$ ? "Keeps playing" : "Pauses away"}</span>
				<button
					role="switch"
					aria-checked={$background$}
					on:click={() => turn_background(!$background$)}
				>
					{$background$ ? "On" : "Off"}
				</button>
			</div>
		</section>

		<!-- **The pose** (`@stores/pose`, `docs/vidni.md` §1) — this device's
		     screen or hand, beside background sound because it is the same kind of
		     fact: this box's, not the account's.

		     **In the app it is offered only where there is a touchscreen**: a hand's
		     whole UI is hands, so a device with no touch is forced `screen` and says
		     so in a sentence, never as a switch nobody in the room can reach to
		     undo.

		     **In a browser the word is the person's** (there is no hardware answer to
		     force it), and it is this browser's — kept in `localStorage` and taken at
		     the tab's next load, so a page that becomes a screen still has this row
		     to come back through until it does. `browser_pose($word$)` is what the
		     row draws: the word it kept, mapped by the store's one browser rule. -->
		{#if in_app}
			<section class="strip fc">
				<h2>Screen</h2>
				{#if $touch$}
					<p class="hint">
						A screen shows what another hand sends to it, alone, for the room.
						A hand is the app you know. This device only.
					</p>
					<div class="row">
						<span>{$pose$ === "screen" ? "A screen" : "A hand"}</span>
						<span class="seg">
							<button
								aria-pressed={$pose$ === "screen"}
								on:click={() => turn_pose("screen")}
							>
								Screen
							</button>
							<button
								aria-pressed={$pose$ === "hand"}
								on:click={() => turn_pose("hand")}
							>
								Hand
							</button>
						</span>
					</div>
				{:else}
					<p class="hint">
						This device has no touchscreen, so it is always a screen — a hand's
						controls are taps nobody in the room can reach. This device only.
					</p>
				{/if}
			</section>
		{:else}
			<section class="strip fc">
				<h2>Screen</h2>
				<p class="hint">
					A screen shows what another hand sends to it, alone, for the room.
					A hand is the app you know. This choice is this browser's, kept here —
					another browser keeps its own.
				</p>
				<div class="row">
					<span>{kept === "screen" ? "A screen" : "A hand"}</span>
					<span class="seg">
						<button
							aria-pressed={kept === "screen"}
							on:click={() => turn_pose("screen")}
						>
							Screen
						</button>
						<button
							aria-pressed={kept === "hand"}
							on:click={() => turn_pose("hand")}
						>
							Hand
						</button>
					</span>
				</div>
				<p class="hint">
					{#if kept === "screen"}
						Kept in this browser: this tab opens as a screen next time it loads,
						and waits for a hand to send it something.
					{:else}
						Kept in this browser: a cue sent to this tab is refused, and the hand
						that sent it is told.
					{/if}
				</p>
			</section>
		{/if}

		<!-- The system strip: where home is, what build you carry, and the way
		     out. In a browser only the first and last rows mean anything, so
		     only they show. -->
		<section class="strip fc">
			<h2>Your system</h2>
			<div class="row">
				<span>
					Home is <code class="origin">{family?.name ?? home}</code>
					{#if family?.name && box}
						<span class="hint">· <code>{box}</code></span>
					{/if}
				</span>
				{#if in_app}
					<!-- A real page load out of the SPA: the shell's own screen is
					     the one place that can add a family (#change-node,
					     app/src/shell.js). Journals are per family — nothing is lost. -->
					<a class="btn" href="/#change-node">Change family</a>
				{/if}
			</div>
			{#if in_app && info}
				<div class="row">
					<span>
						Talebox {info.version}
						<span class="hint">· {info.target}</span>
					</span>
					<button on:click={check_updates} disabled={checking}>
						{checking ? "Checking…" : "Check for updates"}
					</button>
				</div>
				{#if checked === null}
					<p class="hint">Couldn't ask your box — try again in a bit.</p>
				{:else if checked?.current}
					<p class="hint">You're current.</p>
				{:else if checked}
					{#if checked.href}
						<a class="get" href={checked.href} download={checked.name}>
							<span>
								Talebox {checked.version} is out — you have {checked.running}
							</span>
							<span class="go">{checked.label}</span>
						</a>
					{:else}
						<p class="hint">
							Talebox {checked.version} is out — you have {checked.running},
							and this release carries no build for your machine.
						</p>
					{/if}
					{#if linux_desktop(checked.target)}
						<p class="hint">
							Or let pacman keep you current — your box is an Arch repo:
						</p>
						<pre class="repo"><code>{pacman_snippet(home)}</code></pre>
					{/if}
				{/if}
			{/if}
			<!-- The way out, and the one row on this page that may never hang
			     off another request: it is the cure for every refusal above it,
			     a box that has forgotten you included. It used to sit in the
			     sessions strip, which meant a member the box couldn't read had
			     no button at all — a held cookie and no door. -->
			<div class="row">
				<span>Signed in as <code>{claims.user}</code></span>
				<button on:click={logout}>Sign out</button>
			</div>
			{#if stale}
				<p class="hint">
					Your box doesn't know this sign-in anymore — sign out and back in.
				</p>
			{/if}
		</section>
	</div>
</Gate>

{#if signing_out}
	<Confirm action={sign_out_everywhere} inverted>
		<h2 style="text-align:center">Sign out everywhere?</h2>
		<p style="max-width:24em">
			Every device signed in as you stops working — <b>this one included</b>.
			Sign in again on the ones you keep; your phones enrol themselves the
			moment you do.
		</p>
		<p style="max-width:24em" class="hint">
			This is the button for the phone you left on a train. Signing out
			here only drops the cookie in this browser.
		</p>
	</Confirm>
{/if}

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: 1em;
		align-items: center;
		padding: 1em 1em 2em;
	}
	h1 {
		margin: 0.3em 0;
	}
	/* The home island's strip, worn by a form: one panel per concern. */
	section {
		gap: 0.8em;
		width: min(30em, 100%);
		box-sizing: border-box;
		background: var(--background);
		border: 1px solid var(--border);
		border-radius: 8px;
		padding: 1em 1.2em 1.2em;
	}
	section h2 {
		margin: 0;
		font-size: 1.1em;
	}
	/* Value left, action right — the sessions' rhythm, for every pair. */
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5em 1em;
		flex-wrap: wrap;
	}
	.row button,
	section input {
		/* water.css hands forms 6px right/bottom margins; the rows and the
		   strip's own gap do the spacing here. */
		margin: 0;
	}
	/* the pose's two answers: a segmented pair, because "screen · hand" is a
	   choice between two, not an on/off switch */
	.seg {
		display: flex;
		gap: 0.4em;
	}
	.seg button[aria-pressed="true"] {
		outline: 2px solid var(--text-main);
		outline-offset: 1px;
	}
	.photo-btn {
		position: relative;
		display: flex;
		background: none;
		border: none;
		padding: 0;
		margin: 0;
		cursor: pointer;
		border-radius: 999px;
		font: inherit;
	}
	.photo-btn .add {
		position: absolute;
		right: -0.15em;
		bottom: -0.15em;
		width: 1.7em;
		height: 1.7em;
		display: flex;
		align-items: center;
		justify-content: center;
		border-radius: 999px;
		background: var(--button-base);
		border: 1px solid var(--border);
		color: var(--text-main);
		line-height: 1;
	}
	.photo-btn:hover .add {
		background: var(--button-hover);
	}
	.who {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.4em;
	}
	.name {
		font-size: 1.05em;
		/* Undress water.css's <code> chip so the name, tag and button share
		   a left edge (same move as Identity.svelte). */
		padding: 0;
		background: none;
	}
	.tag {
		font-size: 0.75em;
		color: var(--text-muted);
	}
	.hint {
		font-size: 0.85em;
		color: var(--text-muted);
		margin: 0;
	}
	/* A refusal is the core's own sentence; the colour is all this adds. */
	.err {
		color: var(--tone-bad, red);
	}
	/* The families, moved whole from the identity card (`Identity.svelte`):
	   the rows are the switches; "here" is a stamp, not a second tap target,
	   so the active row is disabled and reads as the answer. */
	.families {
		display: flex;
		flex-direction: column;
		gap: 0.15em;
	}
	.fam {
		font: inherit;
		font-size: 0.9em;
		cursor: pointer;
		display: flex;
		align-items: center;
		gap: 0.5em;
		text-align: left;
		padding: 0.25em 0.45em;
		margin: 0;
		background: none;
		border: 1px solid transparent;
		border-radius: 6px;
		color: var(--text-main);
		text-decoration: none;
	}
	.fam:hover:not(:disabled) {
		background: var(--button-hover);
	}
	.fam:disabled {
		cursor: default;
	}
	.fam.here {
		border-color: var(--border);
	}
	.fam code {
		/* undressed like `.name`: a family row is a row, not a chip */
		padding: 0;
		background: none;
	}
	.fam .tag {
		margin-left: auto;
	}
	.fam.add {
		color: var(--text-muted);
	}
	.parsed {
		font-size: 0.85em;
		opacity: 0.6;
		margin: 0;
	}
	.sessions {
		display: flex;
		flex-direction: column;
	}
	.session {
		display: flex;
		gap: 0.3em 1em;
		align-items: baseline;
		flex-wrap: wrap;
		justify-content: space-between;
		font-size: 0.9em;
		padding: 0.3em 0;
	}
	.session + .session {
		border-top: 1px solid var(--border);
	}
	.session span {
		color: var(--text-muted);
	}
	/* the family's name (or, in a browser, the page origin), undressed like
	   `.name` so the row reads as one line */
	.origin {
		padding: 0;
		background: none;
	}
	/* an <a> wearing the row's button clothes — it's a real page load, not an
	   action, but it sits where every other action sits */
	a.btn {
		background: var(--button-base);
		border: 1px solid var(--border);
		border-radius: 6px;
		padding: 0.4em 0.8em;
		color: var(--text-main);
		text-decoration: none;
		white-space: nowrap;
	}
	a.btn:hover {
		background: var(--button-hover);
	}
	/* the download row, compact twin of home's update strip */
	a.get {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5em 1em;
		flex-wrap: wrap;
		border: 1px solid var(--border);
		border-radius: 6px;
		padding: 0.5em 0.8em;
		text-decoration: none;
		color: var(--text-main);
	}
	a.get:hover {
		background: var(--background-alt);
	}
	.go {
		font-size: 0.85em;
		opacity: 0.7;
		white-space: nowrap;
	}
	pre.repo {
		margin: 0;
		padding: 0.5em 0.8em;
		overflow-x: auto;
	}
</style>
