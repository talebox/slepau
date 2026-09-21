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
		ceiling_from,
		presets_for,
	} from "./store";
	import Knob from "./Knob.svelte";
	import { summary } from "./claims.js";
	import { second_to_pretty, bytes_to_pretty } from "@utils/utils";
	import { notifications } from "/common/stores/notifications";

	/** `{ groups, knobs, claims_shape }`, as the door answered. */
	let schema;
	/**
	 * The doc's boxes, for the one claims control that picks one
	 * (docs/auth_super.md, §11). One extra ask for the whole page — auth
	 * answers 2/s per IP, and this one lands once at boot.
	 */
	let nodes = [];
	actions
		.get_fed()
		.then((v) => v.json())
		.then((v) => {
			if (v?.federated && v.nodes?.length) nodes = v.nodes;
		})
		.catch(() => {});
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
			// A secret answers `set` / `not set`, never a value — so untouched
			// is nothing at all, and only one somebody typed goes in the PUT.
			values[k.name] = k.kind === "secret" ? undefined : k.value;
			was[k.name] = values[k.name];
		}
		schema = answer;
		nonce++;
	}

	function refresh() {
		return actions
			.get_settings()
			.then((v) => v.json())
			.then(seed)
			.catch((e) => notifications.addError(refusal(e)));
	}

	$: groups = schema?.groups ?? [];
	$: in_group = groups.map((g) =>
		(schema?.knobs ?? []).filter((k) => k.group === g.name)
	);
	$: turned = in_group.map((ks) =>
		ks.filter((k) => !same(values[k.name], was[k.name]))
	);
	$: lines = groups.map((g, i) => digest(g, in_group[i], values));
	/** What the box allows, so a person's claim can't promise more (§11). */
	$: ceiling = ceiling_from(schema?.knobs, values);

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
	/**
	 * `…called` is a continuation of the row above it, and a summary has no
	 * above; a knob that already carries its group's name says it once.
	 */
	const plain = (g, t) =>
		t.toLowerCase() === g.title.toLowerCase()
			? ""
			: t.replace(/^…/, "").replace(/^./, (c) => c.toLowerCase()) + " ";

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
			case "text_long":
				return v ? short(v) : "nothing";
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
		for (const k of changed) body[k.name] = values[k.name];
		saving = g.name;
		actions
			.set_settings(g.name, body)
			.then(refresh)
			.then(() => notifications.add("Saved."))
			.catch((e) => notifications.addError(refusal(e)))
			.finally(() => (saving = ""));
	}

	function to_default(g, knob) {
		actions
			.set_settings(g.name, { [knob.name]: null })
			.then(refresh)
			.then(() => notifications.add("Back to default."))
			.catch((e) => notifications.addError(refusal(e)));
	}

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Settings</h1>
<div class="container">
	{#if schema}
		{#each groups as g, i (g.name)}
			<details class="slice">
				<summary>
					<b>{g.title}</b>
					<span class="said">{lines[i]}</span>
					{#if turned[i].length}
						<span class="unsaved">unsaved</span>
					{/if}
				</summary>

				{#if g.sentence}<p class="hint">{g.sentence}</p>{/if}

				{#each in_group[i].filter((k) => !guarded(k)) as knob (knob.name + "#" + nonce)}
					<Knob
						{knob}
						value={values[knob.name]}
						edited={!same(values[knob.name], was[knob.name])}
						claims_shape={schema.claims_shape}
						{nodes}
						{ceiling}
						on:change={(e) => (values[knob.name] = e.detail)}
						on:default={() => to_default(g, knob)}
					/>
				{/each}

				{#each in_group[i].filter(guarded) as knob (knob.name + "#" + nonce)}
					<hr />
					<Knob
						{knob}
						value={values[knob.name]}
						edited={!same(values[knob.name], was[knob.name])}
						claims_shape={schema.claims_shape}
						{nodes}
						{ceiling}
						on:change={(e) => (values[knob.name] = e.detail)}
						on:default={() => to_default(g, knob)}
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
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
		max-width: 44em;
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
