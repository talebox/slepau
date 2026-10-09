import { fetchE, fetchJson } from "@utils/network";

export const actions = {
	// The front desk: who's waiting on you, in one request (docs/ui/auth.md).
	// One request because it is *polled* — auth rate-limits 2/s per IP, so a
	// landing that asked three doors for one screen would 429 on a slow phone.
	get_desk: () => fetchE("/auth/desk"),

	// One list of people — the role is a field on the record, so there is no
	// second (admins) namespace and no site scope (docs/auth_roles.md).
	get_users: (filter) => fetchE(`/auth/users`, { query: filter }),
	revoke_user: (user_id) => fetchE(`/auth/users/${user_id}/revoke`, { method: "POST" }),
	new_user: (user) => fetchJson(`/auth/users`, { method: "POST", body: user }),
	mod_user: (user_id, user) => fetchJson(`/auth/users/${user_id}`, { method: "PATCH", body: user }),
	del_user: (user_id) => fetchE(`/auth/users/${user_id}`, { method: "DELETE" }),
	// A departed name, handed to its next holder — super only, with the
	// password the new holder starts with (docs/auth_roles.md, Decision 5).
	// `fetchJson` sends a string body as-is and the door reads `Json<String>`,
	// so the quotes go on here.
	reclaim_name: (user_id, pass) =>
		fetchJson(`/auth/users/${user_id}/reclaim`, { method: "POST", body: JSON.stringify(pass) }),

	get_invites: () => fetchE(`/auth/invites`),
	new_invite: (invite) => fetchJson(`/auth/invites`, { method: "POST", body: invite }),
	del_invite: (id) => fetchE(`/auth/invites/${id}`, { method: "DELETE" }),

	new_service: (service) => fetchJson(`/auth/services`, { method: "POST", body: service }),

	// The box's settings — the whole schema in one answer: the groups, the
	// knobs, what each one is in force at, and where that came from
	// (docs/auth_super.md §9; `config/knobs.toml`). The page draws itself from this.
	get_settings: () => fetchE(`/auth/settings`),
	// One group at a time back, so a phone saving the models can't clobber the
	// sign-ins. `values` carries only what somebody actually turned; `null` for
	// a knob means back to default — the row is dropped and whatever the box
	// was installed with is underneath again.
	set_settings: (group, values) =>
		fetchJson(`/auth/settings`, { method: "PUT", body: { group, values } }),

	// The four ceremonies. Every write below signs the record at
	// epoch+1 with the family root key — the click *is* the signature.
	get_fed: () => fetchE(`/auth/fed`),
	// The devices somebody registered to be woken — the keeper's read of the
	// push registry, answered without the endpoints (`docs/notifications.md`).
	get_wake: () => fetchE(`/auth/fed/wake`),
	get_node_invites: () => fetchE(`/auth/fed/invites`),
	new_node_invite: (invite) => fetchJson(`/auth/fed/invites`, { body: invite }),
	del_node_invite: (id) => fetchE(`/auth/fed/invites/${id}`, { method: "DELETE" }),
	get_joins: () => fetchE(`/auth/fed/joins`),
	approve_join: (id) => fetchE(`/auth/fed/joins/${id}/approve`, { method: "POST" }),
	del_join: (id) => fetchE(`/auth/fed/joins/${id}`, { method: "DELETE" }),
	flip: (v) => fetchJson(`/auth/fed/flip`, { body: v }),
	// **Where peers dial this box.** `{at, dry_run}`: a line a person typed
	// (one address or a comma-separated few) and whether to sign it. The box
	// reads it the way first boot does — the scheme goes on, an undialable
	// address is refused by name — and a dry run answers what the record would
	// keep, without writing an epoch.
	address: (v) => fetchJson(`/auth/fed/address`, { body: v }),
	// Signs "that box may sign", and sends nothing: `root.k` is carried by
	// hand, from the recovery kit, in person. See RootKey.svelte.
	handover: (v) => fetchJson(`/auth/fed/root/handover`, { body: v }),
	// `{pins, dry_run}`: a dry run answers what would change — which datasets
	// gain or lose a copy on that box — without signing anything.
	set_pins: (node, v) => fetchJson(`/auth/fed/nodes/${node}/pins`, { method: "PUT", body: v }),

	// Your own room. No name in the path: these can only ever be about the
	// token asking, which is what makes them a member's and not an admin's.
	get_sessions: () => fetchE(`/auth/user/sessions`),
	revoke_self: () => fetchE(`/auth/user/revoke`, { method: "POST" }),
};

/**
 * Turns a ceremony's refusal back into the sentence it was written as.
 *
 * `fetchE` rejects with `"<status> <body>"`, and a ceremony's body is
 * `{what, why, hint}` — three sentences chosen server-side so the CLI's
 * wording and the admin's stay one story. Re-wording them here would be a
 * second story, so this only unwraps.
 */
export const refusal = (e) => {
	const body = String(e).replace(/^\d+\s*/, "");
	try {
		const { what, why, hint } = JSON.parse(body);
		return [what && `${what} —`, why, hint].filter(Boolean).join(" ");
	} catch {
		return String(e);
	}
};

/**
 * What each tier means, said the same way everywhere it is offered.
 *
 * `means` is what the box can do; `gets` is which keys actually move,
 * said as a consequence rather than an inventory — a tier is not a
 * permission setting, and the form must not read like one.
 *
 * `by_link` is whether a link can actually deliver it. All three are
 * named everywhere a tier is *shown* — badges, the approve dialog, the
 * node list — but the mint form offers only the deliverable ones.
 * `root.k` never travels: a link granting root would write a document
 * saying that box may sign while the thing that lets it sign stays
 * here. Root is a hand-over, in person, and it has its own ceremony
 * (docs/ui/plan.md).
 */
export const TIERS = [
	{
		tier: "blind",
		name: "Blind holder",
		means: "Holds a full copy of everything, can read none of it.",
		gets: "Gets nothing that opens anything — no device dials it, and promoting it takes a fresh invite.",
		by_link: true,
	},
	{
		tier: "member",
		name: "Member",
		means: "Opens what it holds, and stands by to take over.",
		gets: "Gets the family key. You can't take that back.",
		by_link: true,
	},
	{
		tier: "root",
		name: "Root",
		means: "Signs the document. Exactly one.",
		gets: "Gets everything, except the root secret — that never travels.",
		by_link: false,
	},
];

/**
 * The grant a mint form starts with.
 *
 * **Member, not blind.** Blind is the safe-sounding default and the useless
 * one: the box it makes holds a full copy and opens none of it, no client's
 * dial plan counts it, and promoting it later means another invite. Custody
 * is key possession, chosen at invite time (docs/family.md) — so the default
 * is the box that can actually stand in, and blind is a deliberate tap.
 */
export const new_grant = () => ({
	tier: "member",
	household: "",
	weight: 1,
	mobile: false,
});

/** The lifetimes worth a tap on an invite. The server caps at 7 days. */
export const INVITE_AGES = [
	[60 * 60, "1h"],
	[60 * 60 * 6, "6h"],
	[60 * 60 * 24, "1d"],
	[60 * 60 * 24 * 2, "2d"],
	[60 * 60 * 24 * 7, "7d"],
];

/**
 * The lifetimes worth a tap on the box's login.
 *
 * **Zero leads, and it is not no time.** It is this knob's default, and it
 * means *whatever the binary says* — a day, auth's `MAX_AGE_DEFAULT`. With no
 * rung naming it, a box on its default drew no lit preset and a bare `0` in
 * the box beside them, which reads as a sign-in that expires the moment you
 * make it. Same shape as `storage.log_keep`'s `forever`: a sentinel gets a
 * name, or the page draws it as a number and lies.
 *
 * **And nothing past a week.** Every mint is clamped by auth's
 * `TOKEN_MAX_AGE_CAP` (7d, `slepau/auth/src/lib.rs`), so the `30d` that used
 * to sit at the end was a tap the box would not honour — a promise nothing
 * keeps, which is what a preset ladder is for: every rung is one the box can
 * hold. The box beside the presets still takes any number; it just no longer
 * offers one.
 */
export const LOGIN_AGES = [
	[0, "default (1d)"],
	[60 * 60, "1h"],
	[60 * 60 * 8, "8h"],
	[60 * 60 * 24, "1d"],
	[60 * 60 * 24 * 7, "1w"],
];

/** What a node's share of new data actually means, per step. */
export const WEIGHT_SAYS = [
	"Takes nothing new. It keeps what it already has — for a box you're draining.",
	"A normal share, the same as every other box.",
	"Twice a normal share — for a box with twice the disk.",
	"Three times a normal share.",
	"Four times a normal share.",
];

/** The sizes worth a tap. `0` is no limit — the binary's own answer. */
export const SIZES = [
	[0, "no limit"],
	[1 * 2 ** 30, "1 GB"],
	[5 * 2 ** 30, "5 GB"],
	[20 * 2 ** 30, "20 GB"],
	[100 * 2 ** 30, "100 GB"],
];

/** The counts worth a tap, for a budget that runs every sweep. */
export const COUNTS = [
	[0, "none"],
	[8, "8"],
	[16, "16"],
	[32, "32"],
	[64, "64"],
	[128, "128"],
];

/** The spans worth a tap when a knob hasn't asked for its own ladder. */
export const SPANS = [
	[0, "zero"],
	[60, "1m"],
	[60 * 60, "1h"],
	[60 * 60 * 24, "1d"],
	[60 * 60 * 24 * 7, "1w"],
];

/**
 * Which taps are worth offering, per knob.
 *
 * The settings page draws itself from the schema — the door says what the
 * knobs are, and the kind says which control each one wants — so this is the
 * one place on the web side that names a knob, and all it ever chooses is
 * *presets*. A knob with no line here gets its kind's ladder above and is
 * none the worse for it: the box beside the presets takes any value.
 */
export const KNOB_PRESETS = {
	"signin.lasts": LOGIN_AGES,
	// **A chat's budget is in tokens, not in sweeps.** The count ladder above is
	// what a librarian's per-sweep budget wants; a tap of `64` here would wall
	// every chat at 64 tokens, so this knob asks for its own.
	"assistant.context": [
		[0, "no wall"],
		[8_000, "8k"],
		[32_000, "32k"],
		[150_000, "150k"],
	],
	"librarian.sweep_every": [
		[60, "1m"],
		[60 * 5, "5m"],
		[60 * 15, "15m"],
		[60 * 60, "1h"],
	],
	"storage.log_keep": [
		[0, "forever"],
		[60 * 60 * 24 * 90, "90d"],
		[60 * 60 * 24 * 365, "1y"],
	],
	"storage.scrub_every": [
		[60 * 60 * 24, "daily"],
		[60 * 60 * 24 * 7, "weekly"],
	],
};

const LADDERS = { secs: SPANS, bytes: SIZES, count: COUNTS };

/** The taps this knob offers — its own, else its kind's. */
export const presets_for = (knob) =>
	KNOB_PRESETS[knob.name] || LADDERS[knob.kind] || [];

/**
 * The knobs that stand apart and are asked about before they go on.
 *
 * A shell is the keeper's (docs/auth_super.md, §10), so it is not one more
 * toggle in a list of tools and it does not flip on a stray tap. Keyed by
 * knob name here, for the same reason the presets are: the page itself knows
 * no names.
 */
export const GUARDED = {
	"assistant.shell": {
		title: "A shell on this box?",
		says: "Real commands, on this machine, in the assistant's hands. Off is right for almost every box.",
	},
};
