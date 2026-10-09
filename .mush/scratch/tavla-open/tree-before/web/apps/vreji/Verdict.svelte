<script>
	/**
	 * The first line: *is our data safe?* — and, behind it, the drawer.
	 *
	 * The line is the headline and the dot from `/vreji/safety`, plus when the
	 * last backup was. That much is also on Home (docs/ui/vreji.md, "Home
	 * demotes, vreji absorbs"); the detail is only here.
	 *
	 * **The drawer, not a takeover** (the second pass): expanded, it lays out
	 * in two columns on desktop — the checks one side, the machine's history
	 * the other. The history speaks sentence-first with sparklines, every
	 * piece rendering only when its data exists, so a box that never
	 * federated or never sealed shows no empty frames — except growth, which
	 * says so in a sentence when the pool holds bytes and the seal family
	 * answered nothing (`history.js::shape_growth`).
	 *
	 * **Checks, not stats.** Quiet is one line (the watchman's rule, kept
	 * here too): the reasons say what's wrong and what to do, three short
	 * dot-lines say what a caretaker always glances at — backup, damage,
	 * disk — and the rest of the table folds behind "the numbers". The dots
	 * come from the server's `checks`, where the judging already happened;
	 * nothing is judged twice on the client.
	 *
	 * The history loads when the drawer opens and repolls only while it's
	 * open: details on demand, and the room's ten questions per paint stay
	 * ten.
	 */
	import { bytes_to_pretty, plural } from "@utils/utils";
	import { checklist_of, disk_row, dot_of, line_of } from "@utils/verdict";
	import PassedSince from "@comps/PassedSince.svelte";
	import Lanes from "@comps/paint/Lanes.svelte";
	import Spark from "@comps/paint/Spark.svelte";
	import { room$, history$, toggle_history, mark_time, SPACE_CAP } from "./store";

	/** Marks cap here; "more" reveals the rest. */
	const MARK_CAP = 6;
	let all_marks = false;

	$: safety = $room$.data?.verdict;
	$: hist = $history$.data;

	// The copy is `@utils/verdict`'s, held by `node --test` beside it.
	// Per-check tones, by id. Checks the seal/scrub lines don't already show
	// fold behind "the numbers"; when all of them pass, the fold's one line
	// can honestly say so.
	$: line = line_of(safety);
	$: checks = checklist_of(safety);
	$: disk = disk_row(safety?.disk);

	/** "Your tale is 12 GB, +300 MB this month." */
	$: growth_sentence = (g) =>
		g.pool != null
			? `Your tale is ${bytes_to_pretty(g.pool)}${
					g.delta > 0 ? `, +${bytes_to_pretty(g.delta)} this month` : ""
			  }.`
			: `+${bytes_to_pretty(g.delta)} this month.`;

	/** "Most of it is attic files — 240 GB, mostly from anna-old-laptop." */
	$: space_sentence = (s) =>
		`Most of it is ${s.top_place} — ${bytes_to_pretty(s.top_size) ?? "0 B"}${
			s.top_machine ? `, mostly from ${s.top_machine}` : ""
		}.`;

	/** "38 GB free, shrinking ~2 GB/month." */
	$: disk_sentence = (d) => {
		const trend = !d.per_month
			? d.steady
				? ", holding steady"
				: ""
			: d.per_month < 0
			? `, shrinking ~${bytes_to_pretty(-d.per_month)}/month`
			: `, growing ~${bytes_to_pretty(d.per_month)}/month`;
		return `${bytes_to_pretty(d.free)} free${trend}.`;
	};
</script>

{#if $room$.data}
	{#if !safety}
		<!-- Unknown is not a state of your data, it's a state of our knowledge:
		     a hollow dot says so without claiming amber, and there is no room
		     to link to. -->
		<p class="line verdict">
			<span class="dot {line.dot}" />
			<span class="text headline">{line.headline}</span>
			<span class="detail muted">{line.detail}</span>
		</p>
	{:else}
		<details
			class="verdict-detail"
			on:toggle={(e) => toggle_history(e.currentTarget.open)}
		>
			<summary class="line verdict">
				<span class="dot {line.dot}" />
				<span class="text headline">{line.headline}</span>
				{#if line.seal}
					<span class="detail muted">
						backed up <PassedSince epoch_seconds={line.seal.at} /> ago
					</span>
				{:else}
					<span class="detail muted">never backed up</span>
				{/if}
			</summary>

			<div class="drawer">
				<div class="drawer-col">
					{#each line.reasons as reason}
						<p class="reason">{reason}</p>
					{/each}

					<!-- The checklist: what a caretaker glances at, each line with
					     its own dot. Disk carries no dot — the screen doesn't judge
					     it (yet), and an invented green would be worse than none. -->
					<div class="checks">
						<p class="check">
							<span class="dot {dot_of(checks.states.seal)}" />
							{#if safety.seal}
								<span
									>backed up <PassedSince epoch_seconds={safety.seal.at} /> ago</span
								>
								<span class="muted"
									>snapshot #{safety.seal.seq}, {plural(
										safety.seal.chunks,
										"piece",
									)}</span
								>
							{:else}
								<span>never backed up</span>
							{/if}
						</p>
						<p class="check">
							<span class="dot {dot_of(checks.states.scrub)}" />
							{#if safety.scrub}
								{#if safety.scrub.corrupt > 0}
									<span>{plural(safety.scrub.corrupt, "file")} damaged</span>
									<span class="muted"
										>of {safety.scrub.checked} checked, <PassedSince
											epoch_seconds={safety.scrub.at}
										/> ago</span
									>
								{:else}
									<span>no damage</span>
									<span class="muted"
										>{plural(safety.scrub.checked, "file")} checked <PassedSince
											epoch_seconds={safety.scrub.at}
										/> ago</span
									>
								{/if}
							{:else}
								<span>never checked for damage</span>
							{/if}
						</p>
						{#if disk}
							<p class="check">
								<span class="dot none" />
								<span>{bytes_to_pretty(disk.free)} free</span>
								<span class="muted"
									>of {bytes_to_pretty(disk.total)}{#if disk.backups != null},
										backups take {bytes_to_pretty(disk.backups) ?? "0 B"}{/if}</span
								>
							</p>
						{/if}
					</div>

					<!-- The verdict table, moved here from talebox/Safety.svelte
					     ("Home demotes, vreji absorbs"), folded: it is the numbers,
					     and the checklist above is the answers. Minus the backup
					     row — the seal check right above already says it, and the
					     summary line said it first. -->
					<details class="numbers">
						<summary>
							{#if checks.rest_pass}
								<span class="dot" />
								{checks.rest.length === 1
									? "1 more check passes"
									: `${checks.rest.length} more checks pass`}
								<span class="muted">· the numbers</span>
							{:else}
								<span class="muted">the numbers</span>
							{/if}
						</summary>
						<dl>
							<dt>Last check for damage</dt>
							<dd>
								{#if safety.scrub}
									<PassedSince epoch_seconds={safety.scrub.at} /> ago
									<small
										>{plural(safety.scrub.checked, "file")}, {safety.scrub
											.corrupt} damaged</small
									>
								{:else}
									never
								{/if}
							</dd>

							<dt>Disk</dt>
							<dd>
								{#if disk}
									{bytes_to_pretty(disk.free)} free of {bytes_to_pretty(disk.total)}
									{#if disk.backups != null}
										<small
											>backups take {bytes_to_pretty(disk.backups) ?? "0 B"}</small
										>
									{/if}
								{:else}
									—
								{/if}
							</dd>

							<dt>Old backups cleaned up</dt>
							<dd>
								{#if safety.gc}
									{safety.gc.heads_kept} kept, {safety.gc.heads_dropped} dropped
									<small
										>freed {plural(safety.gc.swept, "piece")}, {bytes_to_pretty(
											safety.gc.bytes_freed,
										) ?? "0 B"}</small
									>
								{:else}
									not yet
								{/if}
							</dd>

							<dt>Copies</dt>
							<dd>
								{#if safety.shortfall}
									{safety.shortfall.have} of {safety.shortfall.wanted}, in {plural(
										safety.shortfall.households,
										"household",
									)}
								{:else}
									as many as asked for
								{/if}
							</dd>

							<!-- The log's memory, not an inbox: every conflict this box
							     ever saw, resolved or not. The member's live "waiting on
							     you" number is chunk's (`GET /chunk/conflicts`, on Home);
							     this row answers how often stale writes fork here. -->
							<dt>Conflicting edits, ever</dt>
							<dd>
								{safety.conflicts?.copies == null
									? "—"
									: plural(safety.conflicts.copies, "copy", "copies")}
								{#if safety.conflicts?.last_at}
									<small
										>last <PassedSince
											epoch_seconds={safety.conflicts.last_at}
										/> ago</small
									>
								{/if}
							</dd>

							{#if safety.k_health}
								<dt>Copies across the family</dt>
								<dd>
									{#if safety.k_health.short}
										{safety.k_health.short} of {safety.k_health.checked} short
										{#if safety.k_health.worst_copies}
											<small
												>one is down to {safety.k_health.worst_copies} of {safety
													.k_health.wanted}</small
											>
										{/if}
									{:else}
										all {safety.k_health.checked} where the policy asks
									{/if}
									<small
										>{plural(safety.k_health.households, "household")} to spread
										across</small
									>
								</dd>
							{/if}

							{#if safety.replicas?.length}
								<dt>The other boxes</dt>
								<dd>
									{#each safety.replicas as peer (peer.node)}
										<div>
											<code>{peer.node}</code>
											{#if peer.down}
												not answering
											{:else if peer.current}
												up to date
											{:else}
												behind
											{/if}
											<small
												>last heard <PassedSince epoch_seconds={peer.at} /> ago</small
											>
										</div>
									{/each}
								</dd>
							{/if}

							{#if safety.builds}
								<dt>Builds</dt>
								<dd>
									{#if safety.builds.behind.length || safety.builds.local_behind}
										newest is {safety.builds.newest}
										<small>this box runs {safety.builds.local}</small>
									{:else}
										everybody on {safety.builds.newest}
									{/if}
								</dd>
							{/if}
						</dl>
					</details>
				</div>

				<div class="drawer-col">
					{#if $history$.err}
						<p class="muted">The machine's history isn't answering.</p>
					{:else if !hist}
						<p class="loading">Asking the log…</p>
					{:else}
						{#if hist.lanes.length}
							<div class="piece">
								<h4>peers, this week</h4>
								<Lanes lanes={hist.lanes} labels={hist.lane_labels} />
							</div>
						{/if}

						{#if hist.growth}
							<div class="piece">
								<h4>growth</h4>
								{#if hist.growth.stalled}
									<!-- Bytes in the pool with no seal row behind them, so the
									     curve is missing for a reason worth reading: a piece
									     that vanishes reads exactly like "nothing to show",
									     which is how the seals went missing at all. -->
									<p class="sentence">
										{bytes_to_pretty(hist.growth.stalled) ?? "0 B"} of backups, and
										nothing sealed in three months.
									</p>
								{:else}
									<p class="sentence">{growth_sentence(hist.growth)}</p>
									<Spark buckets={hist.growth.buckets} height={40} wide area />
								{/if}
							</div>
						{/if}

						{#if hist.space}
							<div class="piece">
								<h4>what's taking the space</h4>
								<p class="sentence">{space_sentence(hist.space)}</p>
								<details class="numbers">
									<summary><span class="muted">the numbers</span></summary>
									<dl>
										<dt>By place</dt>
										<dd>
											{#each hist.space.places as [name, size, count] (name)}
												<div>
													{name} — {bytes_to_pretty(size) ?? "0 B"}{#if count != null}
														<span class="muted">{plural(count, "file")}</span>{/if}
												</div>
											{/each}
										</dd>

										{#if hist.space.people.length}
											<dt>By person</dt>
											<dd>
												{#each hist.space.people.slice(0, SPACE_CAP) as p (p.user)}
													<div>
														<code>{p.user}</code>
														{bytes_to_pretty(p.size) ?? "0 B"}
													</div>
												{/each}
												{#if hist.space.people.length > SPACE_CAP}
													<div class="muted">
														…and {hist.space.people.length - SPACE_CAP} more
													</div>
												{/if}
											</dd>
										{/if}

										{#if hist.space.machines.length}
											<dt>By machine</dt>
											<dd>
												{#each hist.space.machines.slice(0, SPACE_CAP) as m (m.host)}
													<div>
														<code>{m.host}</code>
														{bytes_to_pretty(m.size) ?? "0 B"}
													</div>
												{/each}
												{#if hist.space.machines.length > SPACE_CAP}
													<div class="muted">
														…and {hist.space.machines.length - SPACE_CAP} more
													</div>
												{/if}
											</dd>
										{/if}
									</dl>
								</details>
							</div>
						{/if}

						{#if hist.disk}
							<div class="piece">
								<h4>disk</h4>
								<p class="sentence">{disk_sentence(hist.disk)}</p>
								<Spark buckets={hist.disk.buckets} height={40} tone="ok" wide area />
							</div>
						{/if}

						{#if hist.marks.length}
							<div class="piece">
								<h4>marks, this month</h4>
								<!-- No chip on a mark: these are machine records, and the
								     ledger is the human half — a key chip here would
								     repaint every panel onto nothing. The mark is the
								     detail. -->
								{#each all_marks ? hist.marks : hist.marks.slice(0, MARK_CAP) as m (m.time + m.text)}
									<div class="mark" class:red={m.red}>
										<span
											>{m.text}{#if m.n > 1}
												<span class="muted">×{m.n}</span>{/if}</span
										>
										<span class="muted">{mark_time(m.time)}</span>
									</div>
								{/each}
								{#if hist.marks.length > MARK_CAP && !all_marks}
									<button class="more" on:click={() => (all_marks = true)}>
										{hist.marks.length - MARK_CAP} more
									</button>
								{/if}
							</div>
						{/if}
					{/if}
				</div>
			</div>
		</details>
	{/if}
{/if}
