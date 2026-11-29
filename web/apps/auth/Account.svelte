<script>
	/**
	 * Your account — the self-service door every member reaches from the
	 * identity card's "Settings", regardless of which island they're in.
	 *
	 * **Four rooms, in the order a person comes for them.** The page used to be
	 * a flat stack of strips in table order — the photo, then a claim table,
	 * then a browser store, then the shell's own facts — and every visit read
	 * the whole dump to find the one thing it came for (the owner: *"it's
	 * getting crowded… it needs better structure"*). It is grouped now by the
	 * question, not by the table the answer came from:
	 *
	 *   You            what you are to the system: face, standing, birthtime,
	 *                  the one export of everything you wrote, and the
	 *                  allowances somebody turned on your record — a sentence,
	 *                  with the table one press under it (docs/auth_super.md
	 *                  §11).
	 *   Connected      who and what this account is attached to: the families
	 *                  this install carries (docs/family_client.md,
	 *                  "Multi-family"), and the sign-ins that would still work
	 *                  (docs/ui/auth.md, "Account — the member's room").
	 *   This machine   the box the page stands on: where home is, the build,
	 *                  which road reaches it (@utils/reach), the machine's
	 *                  screens panel (the full inline density — every screen,
	 *                  its record and clock, its home, its holding and its
	 *                  transport), and the three switches that are this
	 *                  device's word — Chat alerts, Background sound and the
	 *                  Screen/Hand pose (docs/ui/chrome.md, "The sound, once";
	 *                  docs/vidni.md §1 and §7.13).
	 *   The way out    the two acts that end a session, the one that ends all
	 *                  of them last.
	 *
	 * The rule: **a fact is drawn once, in the room whose question it answers,
	 * and only as big as its question.** Anything long is a summary line with
	 * its detail one press below (`<details>`); anything short is a row; a
	 * setting is a control, not a paragraph. "Your system" and "This box" were
	 * the same room said twice — one held the home and build rows, the other
	 * the reach line — so they are one card now.
	 *
	 * **The two Screen sections, said once.** The page carried two
	 * `<h2>Screen</h2>` blocks because the question has two answers, and each
	 * had always been written where it was answered: in the app the hardware
	 * decides (a touchscreen offers screen/hand, a device with no touch is
	 * always a screen, and the sentence says so instead of offering a switch);
	 * in a browser there is no hardware answer, so the word is the person's and
	 * `@stores/pose` keeps it for the tab's next load. Only one branch ever
	 * rendered, but the source said the heading twice. They are one card now —
	 * one heading, and the sentence branches by device, which is the only thing
	 * that ever differed.
	 *
	 * **The screens are the page's one big object.** The machine's full panel
	 * (`ScreensPanel.svelte`, `mode="panel"`) mounts inline in the machine
	 * zone, full width under *This box*: every screen that is up, in the
	 * component's own panel density, with the whole truth beside each row and
	 * every press inline. The page draws no screen fact of its own — a screen's
	 * name, record, clock, home, holding and transport are the panel's, and this
	 * page owes none of them a second sentence (docs/vidni.md §7.13).
	 *
	 * Not behind the admin gate: this is yours, not the panel's. The panel
	 * (`AdminPanel.svelte`) is the admin-only sibling; this is the one every
	 * logged-in member may open — **and only a member**, which it now says for
	 * itself. Deliberately open to everyone with a session, accidentally open
	 * to ghosts, until `Gate` (docs/ui/auth.md, the access matrix).
	 *
	 * What used to be chunk's `Settings.svelte` broke into three fates
	 * (docs/ui/plan.md, "Cross-cutting chores"): photo + birthday moved here
	 * (auth-owned); the device-local view knobs (zoom, preview, details) stayed
	 * in chunk's `local_settings$`, toggled in-situ; experimental_features,
	 * lojban and the location setting were removed.
	 *
	 * **A member's front desk.** Until now only an admin could see or refuse a
	 * member's outstanding tokens, which left everybody else with no answer to
	 * "my phone is gone" — so the sign-ins and one *Sign out everywhere* live
	 * here, self-scoped: no name in the request, so it can only ever be about
	 * you.
	 */
	import { user_claims, user_promise, user_assert_logged_in } from "@stores/user";
	import { standing } from "@utils/standing";
	import { notifications } from "/common/stores/notifications";
	import { fetchE, fetchJson } from "@utils/network";
	import Confirm from "@comps/Confirm.svelte";
	import Gate from "@comps/Gate.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import UserImg from "@comps/UserImg.svelte";
	import { login, logout, plural, second_to_pretty } from "@utils/utils";
	import { ua_pretty } from "@utils/ua";
	import { in_app, app_info, families, family_info, switch_family } from "@stores/bridge";
	import { share_origin } from "@utils/origin";
	import { my_addrs, reach_line } from "@utils/reach";
	import { app_href } from "@stores/registry";
	import { check_update, linux_desktop, pacman_snippet } from "@utils/updates";
	import { actions, refusal } from "./store";
	import { bytes_to_pretty } from "@utils/utils";
	import Claims from "./Claims.svelte";
	import ScreensPanel from "../talebox/ScreensPanel.svelte";
	import { is_set, summary } from "./claims.js";
	import { parseDate } from "chrono-node";
	import { shown, turn_off, turn_on } from "@stores/alerts";
	import { background$, turn as turn_background } from "@stores/background";
	import { pose$, touch$, word$, browser_pose, turn as turn_pose } from "@stores/pose";

	/** The browser row's state: the word this browser kept, mapped by the store's
	 *  one browser rule (the app's row draws the resolved `$pose$` instead). */
	$: kept = browser_pose($word$);

	// ── the device's word ─────────────────────────────────────────────────
	// **Chat alerts** (`@stores/alerts`): tavla's tab can bubble a message
	// while it is hidden, and this is the one deliberate ask for it. It is a
	// **device** fact, not an account one — the browser owns the permission
	// (one answer per origin, and the shell serves every island from one), so
	// the switch reads the real permission and says a denial rather than
	// pretending. `turn_on` waits for this hand's tap, so nothing is asked on
	// load; in the app there is no tab voice at all (`notify.rs` is the voice),
	// so the card does not stand.
	let alerts = in_app ? "unsupported" : shown();
	async function toggle_alerts() {
		alerts = alerts === "on" ? turn_off() : await turn_on();
	}

	// ── who you are ───────────────────────────────────────────────────────
	// The photo and the birthdate are auth-owned claims (they ride the token,
	// so they follow you across devices), and both are PATCHed through
	// `/auth/user` via the `ClaimPatch` whitelist.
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

	// ── what you get ──────────────────────────────────────────────────────
	/**
	 * **The receipt, read-only** (docs/auth_super.md, §11) — your own row of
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
	// Only the claims somebody turned on your record, and only the ones that
	// are somebody else's to turn: your photo and your birthtime have their own
	// controls on this page, and the table says those sentences to an *admin*
	// reading your record. `admin` and `super` are both another hand's — the
	// keeper's own `style` belongs in this receipt, not in the strangers list.
	$: mine_claims = (shape ?? []).filter(
		(c) => (c.who === "admin" || c.who === "super") && is_set(claims, c.name)
	);
	// `/auth/user` answers with the record's envelope (`user`, `role`, `photo`,
	// `birthday`, the token's `iat`/`exp`) as well as its claims. Only the claims
	// are the receipt's business — the envelope is the header above it, and
	// drawing `user` and `iat` as "claims nobody named" was the table talking
	// about the page. A claim a service added is still a stranger, shown as it
	// is.
	const ENVELOPE = new Set(["user", "role", "photo", "birthday", "iat", "exp"]);
	$: receipt = Object.fromEntries(
		Object.entries(claims).filter(([name]) => !ENVELOPE.has(name))
	);
	$: has_receipt = mine_claims.length > 0 || Object.keys(receipt).length > 0;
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

	// ── your sessions ─────────────────────────────────────────────────────
	/** Your own outstanding tokens, and when you last refused them all. */
	let mine;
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
			// and a red banner about a card that isn't there teaches nothing.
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

	sessions();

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

	// ── your data ─────────────────────────────────────────────────────────
	// The exit hatch's self-service half (`docs/talebox_recovery.md`):
	// everything you wrote, materialized to one file, scoped to your read
	// rights, no admin involved. It used to be a strip on home; the *right* is
	// discoverability, and this is the room the identity card already points
	// at (docs/ui/chrome.md, "Relocations").
	//
	// `download` is honoured in the path shape and ignored cross-origin (the
	// subdomain shape), where the browser shows the JSON instead. Either way
	// the bytes are yours. `app_href` is what lets a chunk endpoint be linked
	// from an auth page at all.

	// ── the families this install holds ───────────────────────────────────
	// These rode the identity card, which is mounted on every island's chrome;
	// the list is account-level, like Settings and Sign out, so it lives here
	// (docs/family_client.md, "Multi-family"; docs/ui/chrome.md,
	// "Relocations"). A browser holds none: the bridge answers [], the card
	// stays away, and nothing here invents a family.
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

	// ── this machine ──────────────────────────────────────────────────────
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

	// ── which road reaches this box ───────────────────────────────────────
	// The record's own node row, out of the same door home's strip read it
	// (`/auth/fed`): `my_addrs` takes this box's row and `reach_line` says what
	// its addresses mean (`@utils/reach`) — never the hostname this page is
	// served on (`@utils/hosts` answers a different question). Silent when the
	// box won't answer, like every card here.
	let doc;
	actions
		.get_fed()
		.then((r) => r.json())
		.then((v) => (doc = v))
		.catch(() => {});
</script>

<Gate assert={user_assert_logged_in} what="This is a member's room.">
	<div class="page">
		<!-- Starts past the gear's corner — the notch discipline,
		     docs/ui/chrome.md: this column is no longer centered, so the one
		     line that would sit under the gear owes it the remainder. -->
		<h1 class="notch-clear">Yourself</h1>

		<!-- The face is the control: click to change it. The + always sits on
		     it — that badge *is* the caption, so there's no second button.
		     The shell's own head row (`Identity.svelte`): face, name and
		     standing in one row, so the room below starts where the person
		     does instead of after a portrait. -->
		<div class="who">
			<button
				class="photo-btn"
				on:click={() => photoInput?.click()}
				title={claims.photo ? "Change photo" : "Add a photo"}
				aria-label={claims.photo ? "Change your photo" : "Add your photo"}
			>
				<UserImg size={128} />
				<span class="add" aria-hidden="true">+</span>
			</button>
			<div class="who-said">
				<code class="name">{claims.user}</code>
				{#if standing(claims) !== "member"}<span class="tag"
						>{standing(claims)}</span
					>{/if}
			</div>
			<input
				bind:this={photoInput}
				on:change={photoUpload}
				type="file"
				accept="image/*"
				style="display:none;"
			/>
		</div>

		<p class="zone">You</p>
		<div class="cards">
			<!-- A form is a row: label above, then field and its one act. The
			     parsed answer is the field's own reply, so it sits under it. -->
			<section class="strip">
				<h2>Birthtime</h2>
				<p class="hint">If you wanna set it.</p>
				<div class="field">
					<input
						placeholder="june 20th 1995 at 2am"
						aria-label="Your birthtime"
						bind:value={birthday}
					/>
					<button on:click={saveBirthday} aria-label="Save birthtime">
						Save
					</button>
				</div>
				{#if !!parseDate(birthday)}
					<span class="parsed">Parsed: {parseDate(birthday)}</span>
				{/if}
			</section>

			<section class="strip">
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

			{#if shape.length}
				<section class="strip wide">
					<h2>What you get</h2>
					<p class="hint">
						{summary(shape, receipt, {
							bytes: bytes_to_pretty,
							you: true,
						})}
					</p>
					{#if has_receipt}
						<!-- The sentence above is the answer; the table is the
						     receipt, so it takes one press and no more page. -->
						<details class="fold">
							<summary>Every allowance</summary>
							<Claims
								shape={mine_claims}
								claims={receipt}
								readonly
								defaults={everyone}
								{ceiling}
							/>
						</details>
					{/if}
				</section>
			{/if}
		</div>

		{#if mine || held.length}
			<p class="zone">Connected</p>
			<div class="cards">
				{#if held.length}
					<section class="strip">
						<h2>Families</h2>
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

				{#if mine}
					<section class="strip">
						<h2>Sign-ins</h2>
						<!-- The count is the answer; a device list is a receipt. A
						     signed-out browser still shows until its sign-in runs
						     out on its own, which is what the title says. -->
						<details class="fold">
							<summary
								title="Not a device list: a signed-out browser still shows until its sign-in runs out on its own."
							>
								<b>
									{#if mine.sessions.length}
										{plural(mine.sessions.length, "sign-in", "sign-ins")}
										would still work
									{:else}
										Only this one
									{/if}
								</b>
							</summary>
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
						</details>
						{#if mine.revoked_at}
							<p class="hint">
								You signed out everywhere
								<PassedSince epoch_seconds={mine.revoked_at} /> ago.
							</p>
						{/if}
					</section>
				{/if}
			</div>
		{/if}

		<p class="zone">This machine</p>
		<div class="machine">
			<!-- The box's own rows: where home is (its spoken name, and the box
			     carrying it — `family_get`), the build you run, and which road
			     reaches it. They were two strips ("Your system" and "This box")
			     because they arrived from two places; they are one fact. -->
			<section class="strip">
				<h2>This box</h2>
				<div class="row">
					<span>
						Home is <code class="origin">{family?.name ?? home}</code>
						{#if family?.name && box}
							<span class="hint">· <code>{box}</code></span>
						{/if}
					</span>
					{#if in_app}
						<!-- A real page load out of the SPA: the shell's own screen
						     is the one place that can add a family (#change-node,
						     app/src/shell.js). Journals are per family — nothing is
						     lost. -->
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
				{#if doc}
					<p class="hint">{reach_line(my_addrs(doc))}</p>
				{/if}
			</section>

			<!-- **The machine's screens** (`@stores/screens`, `docs/vidni.md`
			     §7.1–§7.13): the full panel, not the shell's popup. Every screen that
			     is up, its record and clock, its home, who holds it, and every press
			     inline — so this page says none of those facts twice. Full width and
			     under *This box*: it is the page's one big object. -->
			<section class="strip">
				<h2>Screens</h2>
				<ScreensPanel mode="panel" />
			</section>

			<!-- The device's own switches, side by side while there is room: each
			     is a card because each is a different question, but three rows do
			     not need three screens of height. -->
			<div class="settings">
				{#if !in_app}
					<!-- **Chat alerts** (`@stores/alerts`): the switch that lets
					     tavla's tab bubble a hidden chat, asked once and remembered
					     on this device. The browser owns the permission, so the
					     switch reads it and a denial is said; only a browser has
					     one — in the app tavla's voice is `notify.rs`, and this
					     tab's voice is not built there. -->
					<section class="strip">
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

				<!-- **Background sound** (`@stores/background`): whether *this
				     device* keeps the family's one media element playing while the
				     page is hidden — a device fact, not an account one (a browser
				     holds the tab, a phone holds the app, and the same person's
				     other phone keeps its own word). Not `in_app`-gated: a webview
				     has a hidden state too. ON by default, so nobody's session
				     changes until they say so; where it is off, `@stores/sound`
				     pauses on the way out and keeps the position. -->
				<section class="strip">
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

				<!-- **The pose** (`@stores/pose`, `docs/vidni.md` §1) — this
				     device's screen or hand. **One card, two devices**: in the app
				     the hardware answers (only a touchscreen is offered the pair; a
				     device with no touch is always a screen and says so, never a
				     switch nobody in the room can reach to undo). In a browser
				     there is no hardware answer, so the word is the person's and the
				     store keeps it for the tab's next load — which is why the row
				     stays readable after the tap that changes it. -->
				<section class="strip">
					<h2>Screen</h2>
					{#if in_app}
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
					{:else}
						<p class="hint">
							A screen shows what another hand sends to it; a hand is the
							app you know. This is this browser's choice.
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
								Kept in this browser: this tab opens as a screen next load,
								and waits for a hand.
							{:else}
								Kept in this browser: a cue sent here is refused, and the
								sender is told.
							{/if}
						</p>
					{/if}
				</section>
			</div>
		</div>

		<p class="zone">The way out</p>
		<!-- The one row that may never hang off another request: it is the cure
		     for every refusal above it, a box that has forgotten you included.
		     It used to sit in the sessions strip, which meant a member the box
		     couldn't read had no button at all — a held cookie and no door.
		     The everywhere act is the dangerous one, so it is last and it is
		     tinted; it only exists when the sign-ins answer exists. -->
		<section class="strip danger">
			<h2>Signing out</h2>
			<div class="row">
				<span>Signed in as <code>{claims.user}</code></span>
				<button on:click={logout}>Sign out</button>
			</div>
			{#if stale}
				<p class="hint">
					Your box doesn't know this sign-in anymore — sign out and back in.
				</p>
			{/if}
			{#if mine}
				<div class="row">
					<span class="hint">
						{#if mine.sessions.length}
							{plural(mine.sessions.length, "sign-in", "sign-ins")} would stop
							working — this one included.
						{:else}
							This device's sign-in would stop working.
						{/if}
					</span>
					<button class="bad" on:click={() => (signing_out = true)}>
						Sign out everywhere
					</button>
				</div>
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
		gap: 0.8em;
		width: 100%;
		max-width: 46em;
		margin-inline: auto;
		padding: 0.6em 0 2em;
		box-sizing: border-box;
	}
	h1 {
		/* longhand only: `.notch-clear` owns the inline margins, and a scoped
		   `h1` rule (0,1,1) would outrank the class's own (0,1,0). */
		margin-top: 0.2em;
		margin-bottom: 0;
	}
	/* A room's name, not a heading of its own: the cards under it keep the
	   page's one heading level, and the label is read as the group it is. */
	.zone {
		margin: 0.35em 0 -0.15em;
		font-size: 0.72em;
		letter-spacing: 0.09em;
		text-transform: uppercase;
		color: var(--text-muted);
	}
	/* Two cards share a line once there is room for two; a `.wide` card (a
	   table, the box's rows) keeps its own. `auto-fit` is what lets a lone
	   card (families in the app, sign-ins in a browser) take the row it is
	   in, instead of leaving a hole the width of a card nobody has. */
	.cards {
		display: grid;
		gap: 0.8em;
		grid-template-columns: 1fr;
	}
	@media (min-width: 36em) {
		.cards {
			grid-template-columns: repeat(auto-fit, minmax(min(20em, 100%), 1fr));
		}
		.cards > .wide {
			grid-column: 1 / -1;
		}
	}
	/* One panel per question — the home island's strip (Home.svelte), worn by
	   a page whose questions are grouped. */
	.strip {
		display: flex;
		flex-direction: column;
		gap: 0.55em;
		min-width: 0;
		box-sizing: border-box;
		background: var(--background);
		border: 1px solid var(--border);
		border-radius: 8px;
		padding: 0.75em 1em 0.85em;
	}
	.strip h2 {
		margin: 0;
		font-size: 1.05em;
	}
	/* Value left, action right — the sessions' rhythm, for every pair. */
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.4em 0.8em;
		flex-wrap: wrap;
	}
	.row button,
	.strip a.btn,
	.strip input {
		/* water.css hands forms 6px right/bottom margins; the rows and the
		   card's own gap do the spacing here. */
		margin: 0;
	}
	/* water.css's buttons are a page's primary act (10px 30px of air); a
	   switch inside a settings card is a row's answer, and its padding is
	   what kept a state and its switch from sharing one line. */
	.strip button {
		padding: 0.35em 0.9em;
	}
	/* the birthtime's field and its one act: the field takes the line, the
	   button stays where a hand expects it */
	.field {
		display: flex;
		gap: 0.5em;
		align-items: stretch;
	}
	.field input {
		flex: 1 1 auto;
		min-width: 0;
	}
	.field button {
		white-space: nowrap;
	}
	/* A summary line and its detail: the page's one fold grammar, so a press
	   that opens one opens the next. `details`/`summary` come from water.css
	   as a shaded block with its own marker and padding; a fold is a line of
	   text here, so the block and the browser's marker are undressed and the
	   page's own `▸` is the whole affordance. */
	.fold {
		display: block;
		margin: 0;
		padding: 0;
		background: none;
		overflow: visible;
		border-radius: 0;
	}
	.fold > summary {
		display: block;
		margin: 0;
		padding: 0;
		background: none;
		list-style: none;
		cursor: pointer;
		font-size: 0.9em;
		color: var(--text-muted);
		width: fit-content;
	}
	.fold > summary::-webkit-details-marker {
		display: none;
	}
	.fold > summary::before {
		content: "▸";
		display: inline-block;
		margin-right: 0.4em;
		opacity: 0.6;
		transition: transform 0.15s;
	}
	.fold[open] > summary::before {
		transform: rotate(90deg);
	}
	.fold > summary b {
		color: var(--text-main);
	}
	.fold[open] > :not(summary) {
		margin-top: 0.5em;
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
		flex: 0 0 auto;
	}
	.photo-btn .add {
		position: absolute;
		right: -0.15em;
		bottom: -0.15em;
		width: 1.6em;
		height: 1.6em;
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
		align-items: center;
		justify-content: center;
		gap: 0.9em;
		padding: 0.2em 0 0.3em;
		min-width: 0;
		/* **the face is the page's, and it is centred** (the owner, 2026-11-29: *move
		   this … to be horizontally centered like before*) — the room below is a
		   column of cards, and the one row that is a person sits over its middle, not
		   at its left edge */
	}
	.who-said {
		display: flex;
		flex-direction: column;
		gap: 0.15em;
		min-width: 0;
	}
	.name {
		font-size: 1.1em;
		overflow-wrap: anywhere;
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
	/* The machine zone: the box's rows, the screens panel, then the device's
	   switches in their own grid. */
	.machine {
		display: flex;
		flex-direction: column;
		gap: 0.8em;
	}
	.settings {
		display: grid;
		gap: 0.8em;
		grid-template-columns: repeat(auto-fit, minmax(min(13em, 100%), 1fr));
		/* The cards are different questions, not a table: a short one ends
		   where its answer ends instead of wearing the tallest one's air. */
		align-items: start;
	}
	/* The dangerous act has its own edge — the one place on the page where the
	   colour is a warning, not a house tint. */
	.danger {
		border-color: color-mix(in oklch, var(--tone-bad, red) 45%, var(--border));
	}
	button.bad {
		border-color: color-mix(in oklch, var(--tone-bad, red) 60%, var(--border));
		color: var(--tone-bad, red);
	}
</style>
