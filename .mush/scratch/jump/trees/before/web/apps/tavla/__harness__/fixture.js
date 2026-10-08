/**
 * The fabricated transcript the harness plays — the shapes the box's own views
 * carry (`conversation/view.rs`): `{role, author, name, content, node, at,
 * parts, attachments}`, parts `{kind, text, tools}`, attachments `{id, name,
 * url}`. Modelled on the owner's own `hotom_zodan` ("🐱 The Quatro :)") log
 * (read-only copy at .tmp/dev/tavla/conversations/rubend/hotom_zodan.md):
 * a room of milo / rubend / sara plus the box, the two "Vibe check" charts, a
 * collage, a video, and the long answers that fold.
 *
 * Pure data — no stores, no DOM — so Node can import MANIFEST for the bytes it
 * serves, and the page can import MESSAGES for the store.
 */

/** What the bytes at each record id are: the harness's own kurji. */
export const MANIFEST = {
	// A single picture a user sent (one tile that is the message).
	ranat_dozir_nisum_kudan: { kind: "image", name: "2026-10-01T09:18:47.png", w: 640, h: 400 },
	// The album's pictures.
	nonin_gavam_noduj_dusul: { kind: "image", name: "one.png", w: 480, h: 480 },
	bapir_nulog_bujod_dilol: { kind: "image", name: "two.png", w: 480, h: 480 },
	kotif_gitug_voham_jagof: { kind: "image", name: "three.png", w: 480, h: 480 },
	sohup_dogim_falut_kinar: { kind: "image", name: "four.png", w: 480, h: 480 },
	// A video record: its poster is a picture, its own bytes are mp4.
	kilop_nudav_fohit_zipan: { kind: "video", name: "clip.mp4", w: 640, h: 360 },
	// A picture she wrote into her words (markdown `![]()`).
	kohuf_dukag_vodit_rukos: { kind: "image", name: "duck.png", w: 520, h: 340 },
	// The second "Vibe check": a chart that IS a kurji record — an svg the call
	// drew and kurji kept (`gen_chart` → `tools/kurji.rs`), so the record's own
	// bytes are the drawing.
	hofos_vodit_fahol_zalat: { kind: "svg", name: "vibe.svg", w: 800, h: 480 },
}

export const PEOPLE = { list: [{ user: "milo" }, { user: "sara" }] }

/** The room's people besides me — `room.others` (a room of people, so names
 *  are owed and the fold still applies: `hers` is false). */
export const ROOM = {
	others: ["milo", "sara"],
	assistant: true,
	members: ["milo", "sara", "rubend", "Lyra"],
}

const T = 1791076500 // a fixed day, so day labels and burst clocks are stable

const text = (s) => s

/** The long answer that folds: comfortably past 24rem of prose at 16px. */
const LONG = Array.from({ length: 14 })
	.map((_, i) =>
		`Paragraph ${i + 1}. The vibe of a room is not a number any one person can ` +
		`carry — it is the shape the whole room makes when everybody talks at once, ` +
		`and reading it back is the only way to see what it was.`
	)
	.join("\n\n")

export const MESSAGES = [
	{
		role: "user",
		author: "milo",
		name: "milo",
		content: "Hello",
		node: "juviv_palap_fizut_dogun",
		at: T,
		attachments: [],
	},
	{
		role: "user",
		author: "rubend",
		name: "rubend",
		content: "look at what I found :P in Nigeria",
		node: "sohat_mogis_sizud_dukah",
		at: T + 6,
		attachments: [
			{
				id: "ranat_dozir_nisum_kudan",
				name: "2026-10-01T09:18:47.png",
				url: "/kurji/ranat_dozir_nisum_kudan",
			},
		],
	},
	{
		role: "user",
		author: "sara",
		name: "sara",
		content: "Look at this, cool or no?",
		node: "kipab_dogov_nodij_nisim",
		at: T + 12,
		attachments: [
			{ id: "nonin_gavam_noduj_dusul", name: "one.png", url: "/kurji/nonin_gavam_noduj_dusul" },
			{ id: "bapir_nulog_bujod_dilol", name: "two.png", url: "/kurji/bapir_nulog_bujod_dilol" },
			{ id: "kotif_gitug_voham_jagof", name: "three.png", url: "/kurji/kotif_gitug_voham_jagof" },
			{ id: "sohup_dogim_falut_kinar", name: "four.png", url: "/kurji/sohup_dogim_falut_kinar" },
		],
	},
	{
		role: "user",
		author: "milo",
		name: "milo",
		content: "and a clip from the party",
		node: "doloh_vamap_nisoz_titin",
		at: T + 18,
		attachments: [
			{ id: "kilop_nudav_fohit_zipan", name: "clip.mp4", url: "/kurji/kilop_nudav_fohit_zipan" },
		],
	},
	{
		role: "assistant",
		name: "Lyra",
		content: LONG,
		node: "sitam_vajiv_fohom_pafod",
		at: T + 24,
		parts: [
			{ kind: "reasoning", text: "The user wants a read on the room. Let me think it through." },
			{ kind: "text", text: LONG },
		],
		attachments: [],
	},
	{
		role: "assistant",
		name: "Lyra",
		content: "![Vibe check — messages so far](/tavla/charts/dikof_navok.svg)\n\nRead it and weep, Milo: zero good vibes, one outright \"nope.\"",
		node: "sozup_damov_buloh_pafid",
		at: T + 30,
		parts: [
			{ kind: "reasoning", text: "A bar chart of the vibe so far, drawn with gen_chart." },
			{
				kind: "tools",
				tools: [
					{
						name: "gen_chart",
						arguments: '{"kind":"bar","title":"Vibe check — messages so far"}',
						result:
							'{"id":"dikof_navok","kind":"bar","theme":"grafana","url":"/tavla/charts/dikof_navok.svg"}',
						done: true,
					},
				],
			},
			{
				kind: "text",
				text:
					"![Vibe check — messages so far](/tavla/charts/dikof_navok.svg)\n\nRead it and weep, Milo: zero good vibes, one outright \"nope.\" Rubend's carrying the room at 4/4.",
			},
		],
		attachments: [],
	},
	{
		role: "assistant",
		name: "Lyra",
		content:
			"![Vibe check — round two](/kurji/hofos_vodit_fahol_zalat)\n\nUpdated. You've clawed your way back up to two good ones, Milo.",
		node: "sohib_gotak_sozum_vipov",
		at: T + 40,
		parts: [
			{ kind: "reasoning", text: "Rebuild the vibe chart with the messages so far." },
			{
				kind: "tools",
				tools: [
					{
						name: "gen_chart",
						arguments: '{"kind":"bar","title":"Vibe check — round two"}',
						result:
							'{"id":"liruj_nudaz","kind":"bar","theme":"grafana","url":"/kurji/hofos_vodit_fahol_zalat","saved":"kurji"}',
						done: true,
					},
				],
			},
			{
				kind: "text",
				text:
					"![Vibe check — round two](/kurji/hofos_vodit_fahol_zalat)\n\nUpdated. You've clawed your way back up to two good ones, Milo, but Rubend's still lapping the field at 7\u20130.",
			},
		],
		attachments: [],
	},
	{
		role: "assistant",
		name: "Lyra",
		content: "Here is the duck you asked for. ![a duck](/kurji/kohuf_dukag_vodit_rukos)",
		node: "zuvur_kinad_fohov_balut",
		at: T + 50,
		parts: [
			{ kind: "reasoning", text: "gen_image made the picture; embed its url as markdown." },
			{
				kind: "tools",
				tools: [
					{
						name: "gen_image",
						arguments: '{"prompt":"a duck, watercolour"}',
						result: '[{"url":"/kurji/kohuf_dukag_vodit_rukos"}]',
						done: true,
					},
				],
			},
			{ kind: "text", text: "Here is the duck you asked for. ![a duck](/kurji/kohuf_dukag_vodit_rukos)" },
		],
		attachments: [],
	},
]

/** The answers whose ledger is drawn open (`work_keys`) — so a call's own
 *  pictures (the `.ledger .pictures img` tiles) are in the DOM at mount. */
export const WORK_OPEN = ["zuvur_kinad_fohov_balut"]

/** The size cache a device that has "seen it many times" would hold — what
 *  `lib/sizes.js` learned the last time each record's bytes landed. The
 *  old-route chart is remembered by its **url** (it is not a record:
 *  `lib/inline_charts.js` keys its shape by `id ?? src`), so the warm device
 *  has a box for it before the next fetch. */
export const SIZES_SEED = Object.fromEntries(
	Object.entries(MANIFEST).map(([id, m]) => [id, { w: m.w, h: m.h, at: 1791000000000 }])
)
SIZES_SEED["/tavla/charts/dikof_navok.svg"] = { w: 800, h: 480, at: 1791000000000 }
