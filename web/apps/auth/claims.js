/**
 * **The claims table, read** — the pure half of `Claims.svelte`
 * (docs/auth_super.md, §11).
 *
 * The table itself is `config/claims.toml`, baked into the binary and
 * flattened onto the answers the screens already ask for as `claims_shape`
 * (`GET /auth/users`, `GET /auth/invites`, `GET /auth/settings`). Nothing
 * here knows a claim by name: a row says its `kind`, and a kind is one
 * control, once.
 *
 * Dependency-free on purpose, like `reclaim.js` and `diff.js` — so the
 * sentence a person reads is a function `node --test` can run. The one thing
 * it doesn't do for itself is *say* a size: `bytes_to_pretty` lives behind a
 * Parcel alias, so it comes in as a parameter.
 */

/** A claim is on a record when it has a value there. `null` is not one. */
export const is_set = (claims, name) =>
	claims != null && claims[name] !== undefined && claims[name] !== null;

/** `web_search` reads as three words wherever a person meets it. */
export const words = (name) => String(name ?? "").replace(/_/g, " ");

/**
 * `media_limit` is *media*. A claim's short noun, for the sentence — the
 * title ("Room for photos and video") is the control's label and too long to
 * put in a line of five.
 */
export const noun = (name) => words(String(name ?? "").replace(/_(limit|max)$/, ""));

/** JSON text if it is JSON text, the string itself if it isn't. */
const parsed = (v) => {
	if (typeof v !== "string") return v;
	try {
		return JSON.parse(v);
	} catch {
		return v;
	}
};

/**
 * One claim's value, out of whatever the door said it in.
 *
 * Two shapes reach the web for the same claim: `UserView` JSON-encodes every
 * value into a string (`"5368709120"`, `"[\"weather\"]"`), while an invite
 * and the household's defaults carry the real thing. The kind says which one
 * we wanted either way, so this reads both and answers in JS.
 */
export function decode(kind, v) {
	if (v === undefined || v === null) return undefined;
	const raw = parsed(v);
	switch (kind) {
		case "bytes": {
			const n = Number(raw);
			return Number.isFinite(n) ? n : undefined;
		}
		case "set_of":
			// Forgiving the same way `claims::set_parse` is: a lone string is
			// a list of one, and anything else is nothing rather than a crash.
			if (typeof raw === "string") return [raw];
			return Array.isArray(raw) ? raw.filter((s) => typeof s === "string") : [];
		default:
			return typeof raw === "string" ? raw : String(raw);
	}
}

/**
 * **Does empty mean all of them?**
 *
 * `tools` defaults to yes and is taken away; `caps` defaults to no and is
 * given. The table says which as a *field* — `empty = "all" | "none"` — and
 * not as a reading of `resting`, which is prose: rewording a sentence must
 * never silently flip every toggle on the page. Anything but `all` is
 * *none*, which is the safe half.
 */
export const all_by_default = (claim) => claim?.empty === "all";

/** Every option this claim offers, by name. */
export const option_names = (claim) => (claim?.options ?? []).map((o) => o.name);

/**
 * The list a `set_of` claim means right now — the explicit one where there
 * is one, and otherwise what its resting state says: all of them, or none.
 */
export function chosen(claim, value, ceiling) {
	const list = decode("set_of", value);
	if (list?.length) return list;
	return all_by_default(claim) ? offerable(claim, ceiling) : [];
}

/**
 * **Is this row the keeper's to turn, and not the viewer's?** The table's
 * `who = "super"`: only a super may change such a claim — the door refuses
 * anybody else (`auth::claims::keeper_only_change`) — so a screen draws it
 * locked and says `keeper only` rather than offering a switch that cannot
 * move. `keeper` is whether the *viewer* is a super (`@utils/standing`);
 * absent is the safe half.
 */
export const locked = (claim, keeper) => claim?.who === "super" && !keeper;

/**
 * What may be turned on at all — the claim's options, narrowed by the box's
 * own list where there is one. tavla asks box ∩ person; a screen that offered
 * a tool the box has off would be offering a mistake.
 */
export const offerable = (claim, ceiling) => {
	const list = ceiling?.[claim?.name];
	const all = option_names(claim);
	return list ? all.filter((n) => list.includes(n)) : all;
};

/** Is this option on, given the claim's resting default and the ceiling? */
export const has = (claim, value, option, ceiling) =>
	chosen(claim, value, ceiling).includes(option);

/**
 * The next value after a tap, or `null` for *back to resting* — which is what
 * a list that says exactly what the resting state already says should be.
 *
 * `undefined` means the tap is refused: an empty list on an all-by-default
 * claim reads as *all of them*, so there is no way to write **none** and the
 * last toggle stays on (the same guard the box's own tools knob has).
 */
export function toggle(claim, value, option, ceiling) {
	const on = chosen(claim, value, ceiling);
	const next = on.includes(option)
		? on.filter((o) => o !== option)
		: [...offerable(claim, ceiling).filter((o) => on.includes(o) || o === option)];
	if (all_by_default(claim)) {
		if (!next.length) return undefined;
		const all = offerable(claim, ceiling);
		if (all.length && all.every((o) => next.includes(o))) return null;
	} else if (!next.length) {
		return null;
	}
	return next;
}

/**
 * The claims the household page offers as everyone's defaults — an admin
 * claim whose row doesn't say `everyone = false`. `tools` and `caps` do: the
 * box's own knob is the one tools list on the settings page, and a grant is
 * given to somebody, not to whoever signs in next. A row already set stays
 * drawn either way, so a leftover default can still be taken off.
 */
export const for_everyone = (shape, claims) =>
	(shape ?? []).filter(
		(c) => c.who === "admin" && (c.everyone !== false || is_set(claims, c.name)),
	);

/**
 * **Where a control's value comes from** — the three states §11 asks a
 * control to say for itself.
 *
 * `set` on this record, `everyone` from the household's defaults, or
 * `resting` — nothing anywhere, and the control says its resting word.
 */
export function origin(name, claims, defaults) {
	if (is_set(claims, name)) return "set";
	if (is_set(defaults, name)) return "everyone";
	return "resting";
}

/** What this record actually gets: its own, else the household's. */
export const effective = (name, claims, defaults) =>
	is_set(claims, name) ? claims[name] : defaults?.[name];

/**
 * Claims on a record the table has never heard of — shown as they are, with
 * a `×`, and never addable from a screen. The map stays open for services.
 */
export const strangers = (shape, claims) => {
	const known = new Set((shape ?? []).map((c) => c.name));
	return Object.keys(claims ?? {}).filter((n) => !known.has(n));
};

/** A stranger's value, said in as few characters as tell the truth. */
export const said = (v) => {
	const raw = parsed(v);
	return typeof raw === "string" ? raw : JSON.stringify(raw);
};

/**
 * **The summary is a sentence, never a count** (§11).
 *
 * `5 GB of media · no web search`, over what this record *actually gets* —
 * its own claims layered on the household's, because the question a row
 * answers is what this person has, not what somebody typed.
 * Only the claims an admin turns are in it: a photo is not an allowance, and
 * a birthday has its own strip.
 *
 * `you` swaps it into second person for the member's own room.
 */
export function summary(shape, claims, opts = {}) {
	const { defaults, bytes = String, you = false } = opts;
	const parts = [];
	for (const claim of shape ?? []) {
		if (claim.who !== "admin") continue;
		const v = effective(claim.name, claims, defaults);
		if (v === undefined || v === null) continue;
		const phrase = says(claim, v, { bytes, you });
		if (phrase) parts.push(phrase);
	}
	for (const name of strangers(shape, claims)) parts.push(words(name));
	if (!parts.length) return you ? "You get what everyone gets." : "nothing yet";
	const line = parts.join(" · ");
	return you ? line.replace(/^./, (c) => c.toUpperCase()) + "." : line;
}

/** One claim's worth of that sentence. */
function says(claim, value, { bytes, you }) {
	switch (claim.kind) {
		case "bytes": {
			const n = decode("bytes", value);
			// Zero is somebody saying *no limit* out loud — this only runs on a
			// claim that is actually there, so it means it.
			if (!n) return you ? `you have no limit on ${noun(claim.name)}` : `no limit on ${noun(claim.name)}`;
			return you
				? `you have ${bytes(n)} of ${noun(claim.name)}`
				: `${bytes(n)} of ${noun(claim.name)}`;
		}
		case "set_of": {
			const on = chosen(claim, value);
			if (all_by_default(claim)) {
				const off = option_names(claim).filter((o) => !on.includes(o));
				return off.map((o) => `no ${words(o)}`).join(", ");
			}
			if (!on.length) return "";
			const list = on.map(words).join(", ");
			return you ? `you hold ${list}` : list;
		}
		default:
			return "";
	}
}
