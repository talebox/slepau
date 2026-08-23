<script>
	/**
	 * Watched — the watchman (docs/ui/vreji.md). Three canned lenses over the
	 * same two endpoints everything else uses — derived, never configured:
	 * failures (`%_error` by key and ip), new faces (ips whose `first_time`
	 * falls inside the window), ceremonies (where custody changes hands).
	 * Quiet is exactly one line. A line that needs a human links out to the
	 * room with the lever — the button never lives here.
	 */
	import Chip from "./Chip.svelte";
	import Error from "./Error.svelte";
	import { app_href } from "@stores/registry";
	import {
		actions,
		refresh$,
		view$,
		window_params,
		WINDOWS,
		now_s,
		day_pretty,
	} from "./store";

	/** Human phrasing per error key; an unknown key renders as the key. */
	const PHRASES = {
		auth_login_error: "failed logins",
		auth_register_error: "failed signups",
		auth_invite_peek_error: "invite recon",
		auth_invite_redeem_error: "failed invite redemptions",
		media_post_error: "failed uploads",
		chunk_edit_error: "failed edits",
	};

	/** The keys where custody changes hands. */
	const CEREMONIES = [
		"auth_register",
		"auth_invite_%",
		"auth_revoke",
		"auth_device_new",
		"auth_fed_%",
	];

	const by_count_desc = (a, b) => b[1].count - a[1].count;
	const real = (groups) =>
		Object.entries(groups ?? {}).filter(([n]) => n !== "other");

	let out;
	let err = "";

	$: load($view$, $refresh$);
	async function load(view) {
		try {
			out = await gather(view);
			err = "";
		} catch (e) {
			err = e;
		}
	}

	async function gather(view) {
		const def = WINDOWS[view.window];
		// eslint-disable-next-line no-unused-vars
		const { period, ...win } = window_params(view.window);
		const base = { ...view.chips, ...win };
		// "All time" has no window edge; faces read as "lately".
		const faces_start = def.span ? now_s() - def.span : now_s() - 30 * 86400;

		const [by_key, by_ip, faces, ...ceremony_lists] = await Promise.all([
			actions.query({ ...base, key: "%_error", group: "key" }),
			actions.query({ ...base, key: "%_error", group: "ip", top: 8 }),
			// All-time, no buckets, no top: `first_time` is the fact this lens
			// reads, and a brand-new face with one record is exactly the group a
			// top=N fold would roll into "other".
			actions.query({ ...view.chips, group: "ip", from: 0 }),
			...CEREMONIES.map((key) =>
				actions.records({ ...base, key, limit: 5 }).catch(() => []),
			),
		]);

		const new_faces = real(faces.groups)
			.filter(([, g]) => g.first_time >= faces_start)
			.sort((a, b) => b[1].first_time - a[1].first_time);
		const face_set = new Set(new_faces.map(([n]) => n));

		return {
			failures: real(by_key.groups).sort(by_count_desc),
			failure_ips: real(by_ip.groups).sort(by_count_desc),
			face_set,
			new_faces,
			ceremonies: ceremony_lists
				.flat()
				.sort((a, b) => b.time - a.time)
				.slice(0, 8),
			noun: view.window === "all" ? "lately" : def.noun,
		};
	}

	/** A ceremony as {who, verb, subject?} so the names can be chips. */
	const ceremony_parts = (r) => {
		const who = r.user;
		switch (r.key) {
			case "auth_register":
				return { who, verb: "signed up" };
			case "auth_invite_new":
				return { who, verb: "made an invite" };
			case "auth_invite_del":
				return { who, verb: "withdrew an invite" };
			case "auth_invite_redeem":
				return { who, verb: "redeemed an invite" };
			case "auth_revoke":
				return { who, verb: "revoked", subject: r.subject };
			case "auth_device_new":
				return { who, verb: "added a device" };
			case "auth_fed_invite":
				return { who, verb: "invited a box" };
			case "auth_fed_invite_del":
				return { who, verb: "withdrew a box invite" };
			case "auth_fed_join":
				return { who, verb: "asked a box to join" };
			case "auth_fed_approve":
				return { who, verb: "approved a box" };
			case "auth_fed_decline":
				return { who, verb: "turned a box away" };
			case "auth_fed_flip":
				return { who, verb: "moved a pen" };
			case "auth_fed_handover":
				return { who, verb: "handed a pen over" };
			case "auth_fed_pin":
				return { who, verb: "changed a box's pins" };
			default:
				// A custody key this map doesn't know yet still reads as words.
				return { who, verb: r.key.replace(/^auth_/, "").replaceAll("_", " ") };
		}
	};

	$: quiet =
		out &&
		!out.failures.length &&
		!out.new_faces.length &&
		!out.ceremonies.length;
</script>

<section class="band">
	<h2>Watched</h2>

	{#if err}
		<Error {err}>Couldn't ask the watchman: </Error>
	{:else if !out}
		<p class="loading">Asking the log…</p>
	{:else if quiet}
		<p class="quiet-line">Nothing unusual {out.noun}.</p>
	{:else}
		{#each out.failures as [key, g] (key)}
			<p class="watch-line">
				<span class="warn-mark" aria-hidden="true">⚠</span>
				{g.count}
				<Chip kind="key" value={key}>{PHRASES[key] ?? key}</Chip>
				<!-- The sources are one list for every error key together, so
				     they only attach when there is exactly one kind to belong to. -->
				{#if out.failures.length === 1 && out.failure_ips.length}
					from
					{#each out.failure_ips.slice(0, 2) as [ip], j (ip)}{#if j},
						{/if}<Chip kind="ip" value={ip} />{#if out.face_set.has(ip)}
							<span class="muted">(never seen before)</span>{/if}{/each}{#if out.failure_ips.length > 2}
						<span class="muted">and {out.failure_ips.length - 2} more</span>
					{/if}
				{/if}
			</p>
		{/each}

		{#if out.new_faces.length}
			<p class="watch-line">
				first seen {out.noun}:
				{#each out.new_faces.slice(0, 5) as [ip], j (ip)}{#if j}, {/if}<Chip
						kind="ip"
						value={ip}
					/>{/each}{#if out.new_faces.length > 5}
					<span class="muted">and {out.new_faces.length - 5} more</span>
				{/if}
			</p>
		{/if}

		{#each out.ceremonies as r (r)}
			{@const p = ceremony_parts(r)}
			<p class="watch-line">
				{#if p.who}<Chip kind="user" value={p.who} />{:else}Someone{/if}
				{p.verb}
				{#if p.subject}<Chip kind="user" value={p.subject} />{/if}
				<span class="muted">· {day_pretty(r.time)}</span>
			</p>
		{/each}
		{#if out.ceremonies.length}
			<!-- A watchman line may link to the room with the lever; the button
			     never lives here. -->
			<p class="watch-line">
				<a class="lever" href={app_href("auth", "/app")}>front desk →</a>
			</p>
		{/if}
	{/if}
</section>
