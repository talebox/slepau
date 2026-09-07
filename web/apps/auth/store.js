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

	// The box settings — how long a login lasts, and the household's default
	// claims. What the old per-site settings became.
	get_settings: () => fetchE(`/auth/settings`),
	set_settings: (settings) => fetchJson(`/auth/settings`, { method: "PUT", body: settings }),

	// The four ceremonies. Every write below signs the placement doc at
	// epoch+1 with the family root key — the click *is* the signature.
	get_fed: () => fetchE(`/auth/fed`),
	get_node_invites: () => fetchE(`/auth/fed/invites`),
	new_node_invite: (invite) => fetchJson(`/auth/fed/invites`, { body: invite }),
	del_node_invite: (id) => fetchE(`/auth/fed/invites/${id}`, { method: "DELETE" }),
	get_joins: () => fetchE(`/auth/fed/joins`),
	approve_join: (id) => fetchE(`/auth/fed/joins/${id}/approve`, { method: "POST" }),
	del_join: (id) => fetchE(`/auth/fed/joins/${id}`, { method: "DELETE" }),
	flip: (v) => fetchJson(`/auth/fed/flip`, { body: v }),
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
 * (docs/ui/federation.md).
 */
export const TIERS = [
	{
		tier: "blind",
		name: "Blind holder",
		means: "Holds a full copy of everything, can read none of it.",
		gets: "Gets nothing that opens anything.",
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

/** The lifetimes worth a tap on an invite. The server caps at 7 days. */
export const INVITE_AGES = [
	[60 * 60, "1h"],
	[60 * 60 * 6, "6h"],
	[60 * 60 * 24, "1d"],
	[60 * 60 * 24 * 2, "2d"],
	[60 * 60 * 24 * 7, "7d"],
];

/** The lifetimes worth a tap on the box's login. No cap on this one. */
export const LOGIN_AGES = [
	[60 * 60, "1h"],
	[60 * 60 * 8, "8h"],
	[60 * 60 * 24, "1d"],
	[60 * 60 * 24 * 7, "1w"],
	[60 * 60 * 24 * 30, "30d"],
];

/** What a node's share of new data actually means, per step. */
export const WEIGHT_SAYS = [
	"Takes nothing new. It keeps what it already has — for a box you're draining.",
	"A normal share, the same as every other box.",
	"Twice a normal share — for a box with twice the disk.",
	"Three times a normal share.",
	"Four times a normal share.",
];
