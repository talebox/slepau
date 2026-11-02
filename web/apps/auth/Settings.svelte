<script>
	/**
	 * The box's settings — everything a keeper may turn, drawn from the schema
	 * the door hands over (docs/auth_super.md §9-10 — the mechanism and the
	 * page; `config/knobs.toml` is the table).
	 *
	 * **Nothing here knows a knob by name.** `GET /auth/settings` says what the
	 * groups are, what is in each, which control each one wants and where its
	 * value came from; this draws that, in the order it was sent. A knob added
	 * to `config/knobs.toml` shows up here on its own.
	 *
	 * **A group is saved on its own** — a phone saving the models cannot
	 * clobber the sign-ins — and only what somebody actually turned goes in the
	 * body, so a knob stays a row only while it is turned. The `×` beside a
	 * turned knob sends `null` for it: the row is dropped and whatever the box
	 * was installed with is underneath again.
	 *
	 * The page is already behind the super's gate in `AdminPanel.svelte`, so
	 * there is no second one here.
	 */
	import {
		actions,
		refusal,
		GUARDED,
		presets_for,
	} from "./store";
	import Knob from "./Knob.svelte";
	import Address from "./Address.svelte";
	import { summary } from "./claims.js";
	import { rows_in_flight, wire_rows } from "./models.js";
	import { second_to_pretty, bytes_to_pretty } from "@utils/utils";
	import { is_offline } from "@utils/network";
	import Offline from "@comps/Offline.svelte";
	import { notifications } from "/common/stores/notifications";

	/** `{ groups, knobs, claims_shape }`, as the door answered. */
	let schema;
	/** The core says there is no box: the schema can't be read, and one line
	 * says so in place of the knobs it would have drawn. */
	let offline = false;
	/** What every knob would be after Save, seeded from what's in force. */
	let values = {};
	/** …and what it was, so Save sends only what changed. */
	let was = {};
	/** Bumped on every refresh, so the boxes below remount honest. */
	let nonce = 0;
	/** The group with a Save in flight. */
	let saving = "";

	const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

	function seed(answer) {
		values = {};
		was = {};
		for (const k of answer.knobs ?? []) {
			if (k.kind === "catalogue") {
				// A list of objects, and `was` is what "unchanged" means: a deep
				// clone each way, or an edited row would still be the very object
				// `was` holds and `same()` would never see the edit.
				values[k.name] = structuredClone(k.value ?? []);
				was[k.name] = structuredClone(k.value ?? []);
			} else if (k.kind === "secret") {
				// A secret answers `set` / `not set`, never a value — so untouched
				// is nothing at all, and only one somebody typed goes in the PUT.
				values[k.name] = undefined;
				was[k.name] = undefined;
			} else {
				// What the door answered is what the box holds: a binding's value
				// is the row it asks, or nothing, and nothing is a real answer.
				values[k.name] = k.value;
				was[k.name] = k.value;
			}
		}
		schema = answer;
		nonce++;
	}

	/**
	 * The door's whole answer, as the page holds it.
	 *
	 * **It rejects, and says nothing itself.** A caller that swallows the
	 * failure and then says *Saved.* is a screen telling a keeper their change
	 * landed when the box never said so — so the saying is the caller's, in one
	 * `.catch`, and `Saved.` waits on a re-read that worked.
	 */
	function refresh() {
		return actions
			.get_settings()
			.then((v) => v.json())
			.then((v) => {
				offline = false;
				seed(v);
			});
	}

	refresh().catch((e) => {
		if (is_offline(e)) offline = true;
		else notifications.addError(refusal(e));
	});

	$: groups = schema?.groups ?? [];
	$: in_group = groups.map((g) =>
		(schema?.knobs ?? []).filter((k) => k.group === g.name)
	);
	/**
	 * The catalogue's rows **as the page has them** — the in-flight list where
	 * somebody has edited it, else the door's. Found by kind, never by name:
	 * a `binding` anywhere offers exactly what the list holds, so a model
	 * added above is pickable before Save.
	 */
	$: catalogue_knob = (schema?.knobs ?? []).find((k) => k.kind === "catalogue");
	$: catalogue = rows_in_flight(catalogue_knob, values[catalogue_knob?.name]);
	/**
	 * Every knob in the table is a setting this page draws: the old model rows
	 * left it, and with them the inference that answered for a job nobody had
	 * picked (`config/knobs.toml`, `common::models`). So a value the door sends
	 * is a value the keeper may turn, and one changed control is one change.
	 */
	$: turned = in_group.map((ks) =>
		ks.filter((k) => !same(values[k.name], was[k.name]))
	);
	/**
	 * One dim line per band, drawn from what its knobs say right now.
	 */
	$: lines = groups.map((g, i) => digest(g, in_group[i], values));
	/**
	 * Where a band stops being a list and starts being the jobs that pick from
	 * it — one dim line, drawn where that happens. Found by kind: a second
	 * catalogue with a second set of bindings would read the same way.
	 */
	$: first_job = in_group.map((ks) => {
		const drawn = ks.filter((k) => !guarded(k));
		const list = drawn.findIndex((k) => k.kind === "catalogue");
		const job = drawn.findIndex((k) => k.kind === "binding");
		return list >= 0 && job > list ? job : -1;
	});
	/** What the box allows, so a person's claim can't promise more (§11). */
	/**
	 * What the box itself allows, per claim — read off the door's own answer
	 * (`auth::claims::WithClaims.claims_ceiling`, from `assistant.tools`), so a
	 * household cannot grant a tool the box has turned off. The screen computes
	 * nothing here: the box said it.
	 */
	$: ceiling = schema?.claims_ceiling ?? {};

	/**
	 * A group's summary line: what it says right now, never how many things
	 * are in it. What somebody set comes first — that is the answer to "did I
	 * change this?" — and a group nobody has touched says its firsts.
	 */
	function digest(g, ks, values) {
		const set = ks.filter((k) => k.origin?.from !== "default");
		return (set.length ? set : ks)
			.slice(0, 3)
			.map((k) => `${plain(g, k.title)}${said(k, values[k.name])}`)
			.join(" · ");
	}
	/** A knob that already carries its group's name says it once. */
	const plain = (g, t) =>
		t.toLowerCase() === g.title.toLowerCase()
			? ""
			: t.replace(/^./, (c) => c.toLowerCase()) + " ";

	/**
	 * **What a ladder calls a value beats what a formatter makes of it.**
	 *
	 * A preset's label is the only place that knows zero means `forever` on
	 * the activity log and the box's own day on a sign-in. Without this the
	 * summary said `zero` for both — and `second_to_pretty(0)` is `undefined`
	 * anyway, so the bare formatter was never going to answer it.
	 */
	const named = (k, v) => presets_for(k).find(([n]) => n === v)?.[1];

	/** One knob's value, said. */
	function said(k, v) {
		switch (k.kind) {
			case "secret":
				if (v === undefined) return k.value ? "set" : "not set";
				return v ? "will be set" : "will be cleared";
			case "bool":
				return v ? "on" : "off";
			case "secs":
				return named(k, v) ?? (v ? second_to_pretty(v) : "zero");
			case "bytes":
				return v ? bytes_to_pretty(v) : "no limit";
			case "count":
				return String(v ?? 0);
			case "set_of":
				return v?.length ? v.join(", ") : "all";
			case "claims":
				// A sentence, never a count (docs/auth_super.md, §11).
				return summary(schema?.claims_shape, v, { bytes: bytes_to_pretty });
			case "catalogue":
				// How many models there are, or none — never the rows themselves.
				return v?.length
					? `${v.length} ${v.length === 1 ? "model" : "models"}`
					: "none";
			case "binding":
				// The row in force, whatever it is underneath — else nothing.
				return v || "none";
			case "text_long":
				return v ? short(v) : "nothing";
			case "zone":
				// Not a word for nothing: the empty row is the machine's own zone,
				// which is a fact about the box and not an absence (the row's own
				// sentence says the same).
				return v || "the machine's own";
			default:
				return v || "none";
		}
	}
	const short = (v) => {
		const s = v.replace(/\s+/g, " ").trim();
		return s.length > 40 ? s.slice(0, 40) + "…" : s;
	};

	/** A shell stands apart from the tools — see `GUARDED` in store.js. */
	const guarded = (k) => k.name in GUARDED;

	function save(g, i) {
		const changed = turned[i];
		if (!changed.length) return notifications.add("Nothing changed.");
		const body = {};
		for (const k of changed)
			// A catalogue is a list of rows, not one value: `key_set` is the
			// door's answer to the page and an untouched row's key stays the
			// box's own (`models.js::wire_rows`).
			body[k.name] =
				k.kind === "catalogue" ? wire_rows(values[k.name]) : values[k.name];
		saving = g.name;
		actions
			.set_settings(g.name, body)
			.then(refresh)
			.then(() => notifications.add("Saved."))
			.catch((e) => notifications.addError(refusal(e)))
			.finally(() => (saving = ""));
	}

	/**
	 * **Nothing on this page takes a value away.** There is no `×` and no
	 * *back to default*: a control shows what is in force, and a keeper who
	 * wants something else says it — an empty list is every row taken off the
	 * list, an empty secret is `Clear it`. The door still takes a `null` for
	 * any knob (it is what the claims band sends when the last claim goes), and
	 * that is where *the row goes* lives now.
	 */
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Settings</h1>
<div class="container">
	<!-- Not a knob, and above the knob groups: where peers dial this box is a
	     line in the root-signed record, and every change to it is a signature
	     (docs/family_directory.md). The page's doctrine is that nothing here
	     knows a knob by name — this card is the deliberate exception, and it is
	     deliberately not one of the schema's rows. -->
	<Address />
	{#if offline}
		<Offline />
	{/if}
	{#if schema}
		{#each groups as g, i (g.name)}
			<details class="slice">
				<summary title={g.sentence || undefined}>
					<!-- The row lives inside the marker: `summary` is the disclosure
					     triangle's own `display: list-item` (water.css), and a flex
					     row on the element itself takes the ▾ away with it. -->
					<span class="stripe">
						<b>{g.title}</b>
						<span class="said">{lines[i]}</span>
						{#if turned[i].length}
							<span class="unsaved">unsaved</span>
						{/if}
					</span>
				</summary>

				{#each in_group[i].filter((k) => !guarded(k)) as knob, j (knob.name + "#" + nonce)}
					{#if j === first_job[i]}
						<h3 class="sub">Which one does what</h3>
					{/if}
					<Knob
						{knob}
						value={values[knob.name]}
						claims_shape={schema.claims_shape}
						caps={schema.caps}
						{catalogue}
						{ceiling}
						on:change={(e) => (values[knob.name] = e.detail)}
					/>
				{/each}

				{#each in_group[i].filter((k) => guarded(k)) as knob (knob.name + "#" + nonce)}
					<hr />
					<Knob
						{knob}
						value={values[knob.name]}
						claims_shape={schema.claims_shape}
						caps={schema.caps}
						{catalogue}
						{ceiling}
						on:change={(e) => (values[knob.name] = e.detail)}
					/>
				{/each}

				<div class="actions">
					<button
						class="good"
						disabled={saving === g.name}
						on:click={() => save(g, i)}>Save {g.title}</button
					>
				</div>
			</details>
		{/each}
	{/if}
</div>

<style>
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
	}
	/* A band's one line about itself: its title, what it says right now, and
	   whether anybody has turned it. A row — so a long digest gives way to an
	   ellipsis instead of pushing `unsaved` onto a line of its own. */
	.stripe {
		display: flex;
		flex-flow: row;
		gap: 0.5em;
		align-items: baseline;
	}
	/* One line for status, not a paragraph: it says the value and stops. */
	.said {
		opacity: 0.7;
		font-size: 0.9em;
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.unsaved {
		font-size: 0.8em;
		color: var(--tone-warn, orange);
	}
	/* A band with two halves says where the second one starts, once and
	   quietly — the jobs are not another setting, they are what picks. */
	.sub {
		font-size: 0.85em;
		font-weight: normal;
		opacity: 0.55;
		margin: 0.9em 0 0;
	}
	hr {
		width: 100%;
		border: none;
		border-top: 1px solid var(--border);
		margin: 0.5em 0 0;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		margin-top: 1em;
	}
</style>
