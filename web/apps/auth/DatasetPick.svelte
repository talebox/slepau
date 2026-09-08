<script>
	/**
	 * **Pick a dataset** — the one control, wherever a ceremony names one.
	 *
	 * It was a `<input list="datasets">` on Flip and a bare text box on
	 * Pins, and the diagnosis was not CSS: **Android Chrome renders a
	 * `<datalist>`'s options in the keyboard's suggestion strip**, not as a
	 * dropdown. That is where "Move a pen"'s suggestions went. A native
	 * `<select>` is a bottom-sheet picker on the same phone, which is the
	 * right thing — so this is a select, and the universe it offers is
	 * finite because the box already knows it (`DocView.known`: the pool's
	 * heads, plus `<node>/<service>` for every node in force and every
	 * slepau on the spine).
	 *
	 * The web computes nothing. A dataset the doc doesn't know is not
	 * offered, because `PinView::of` would call that pin incomplete — and
	 * offering it is offering a mistake.
	 */

	/** `DocView.known` — every name a ceremony may name, sorted. */
	export let known = [];
	/** `DocView.nodes`, so a group can say which box it is. */
	export let nodes = [];
	/** The chosen name. Bound. */
	export let value = "";
	/** Names already spoken for on this screen — a pin list's other rows. */
	export let exclude = [];
	/** What the empty option says. */
	export let placeholder = "…";

	/** Anything else on the screen already claims these. */
	$: offered = (known || []).filter(
		(d) => d === value || !(exclude || []).includes(d),
	);

	/**
	 * By box, in the order `known` arrived (sorted server-side, so two
	 * answers to one screen list the same options the same way).
	 *
	 * A name with no `<prefix>/` is a pre-chapter-2 dataset — real, still
	 * movable, owned by no box in particular — so it gets a group that says
	 * exactly that instead of being dropped.
	 */
	$: groups = offered.reduce((acc, d) => {
		const [prefix, leaf] = d.includes("/") ? d.split("/") : ["", d];
		const group = acc.find((g) => g.prefix === prefix);
		if (group) group.items.push({ value: d, leaf });
		else acc.push({ prefix, items: [{ value: d, leaf }] });
		return acc;
	}, []);

	/** A box says its tier and household; a stranger says only its name. */
	const label = (prefix, nodes) => {
		if (!prefix) return "no box in the name";
		const node = (nodes || []).find((n) => n.name === prefix);
		return node ? `${node.name} — ${node.tier}, ${node.household}` : prefix;
	};
</script>

<select class="border" bind:value on:change>
	<option value="">{placeholder}</option>
	{#each groups as group (group.prefix)}
		<optgroup label={label(group.prefix, nodes)}>
			{#each group.items as item (item.value)}
				<option value={item.value}>{item.value}</option>
			{/each}
		</optgroup>
	{/each}
</select>

<style>
	select {
		min-width: 12em;
	}
</style>
