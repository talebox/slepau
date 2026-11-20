/**
 * Pixels: **home's gear wall — every registered island on screen, tappable,
 * at every window size** (docs/ui/plan.md, "The gears"; docs/ui/chrome.md,
 * "Home is the machine unfolded").
 *
 * The owner's report (2026-11-20): *"Rilti now shows up as a gear (pretty),
 * but two others are gone now Auth and Vreji?"* — four labelled gears on the
 * wall, two missing, and the two missing are the registry's two claim-gated
 * islands. The wall's contract is that it is *one machine, solved from tooth
 * counts* (`@utils/gears`), so this walk holds it to four facts at every size:
 *
 *   every_gear    the wall carries every island the registry gives a gear
 *                 (`@stores/registry::geared`) — a gear missing from the DOM
 *                 is the owner's report
 *   gears_inside  the whole circle (centre ± its hit radius) is inside the box
 *                 the solver was handed. `preserveAspectRatio="xMidYMid meet"`
 *                 fits the viewBox whole, so a circle outside the box can only
 *                 be a solve that put it there
 *   labels_apart  no two labelled words overlap — a gear whose name is painted
 *                 under another gear's name is a gear you cannot read
 *   tap_reachable `elementFromPoint` at the gear's centre and at its label's
 *                 centre lands inside that gear's own `<a>` — the only honest
 *                 meaning of "tappable" (not "the node exists")
 *
 * …and it runs them **twice**: once as the lane's own user (the box's super,
 * who reaches every island) and once as a **member** the walk registers
 * through auth's own admin door. The member's wall is the owner's screenshot:
 * before the `geared` fix the two `requires` gears were not carried at all —
 * on the wall there is no difference between "closed door" and "no room".
 *
 * The numbers live in `measurements.json` (`shots[<checkpoint>-<size>].wall`
 * and `.gears`), so a red run is a report and not only a stack trace.
 */

/** The flow(s) this module drives; `shoot.mjs` dispatches on the name. */
export const HOME_FLOWS = ["home-gears"]

/**
 * What home's wall is made of: one gear per registry entry with `teeth` and a
 * host. The lane's stack raises auth/chunk/kurji and the registry names the
 * other three, so the wall is six islands — and it must be six for *everyone*,
 * which is the point of the member checkpoint.
 */
const EXPECTED = ["auth", "chunk", "kurji", "rilti", "tavla", "vreji"]

/** The walk's own member, made through auth's admin door (`POST /auth/users`
 *  is a super's, and the second account is a member by default). Real record,
 *  real token: the wall is drawn from the box's own answer to `/auth/user`. */
const MEMBER = { user: "gears", pass: "gears-pass-1" }

let member_token = null
let member_tried = false

/** The bar on whose wall the checker runs. `token` is the lane's own. */
async function member_session(base, token) {
	if (member_tried) return member_token
	member_tried = true
	// A refusal here is not the walk's failure: on a `--base` run the box is
	// somebody else's and making an account in it is not this lane's business.
	// The member checkpoint is then skipped, and says so.
	await fetch(`${base}/auth/users`, {
		method: "POST",
		headers: { cookie: `auth=${token}`, "content-type": "application/json" },
		body: JSON.stringify([MEMBER.user, MEMBER.pass]),
	}).catch(() => {})
	const r = await fetch(`${base}/login`, {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify(MEMBER),
	})
	if (!r.ok) return null
	const cookie = r.headers
		.getSetCookie()
		.map((c) => /^auth=([^;]+)/.exec(c))
		.find(Boolean)
	member_token = cookie ? cookie[1] : null
	return member_token
}

/** Whose eyes the next load is behind. */
async function session(page, base, token) {
	await page.cmd("Network.setCookie", {
		name: "auth",
		value: token,
		url: base + "/",
		path: "/",
		secure: false,
	})
}

/** Load home and wait for a machine with a measured box and a drawn gear. */
async function wall(page, base) {
	await page.goto(`${base}/app`)
	await page.waitFor(
		`!!document.querySelector(".gears-box svg.gears") &&
			document.querySelector(".gears-box").clientWidth > 0 &&
			document.querySelectorAll(".gears-box a.app").length > 0`,
		"the machine's gears",
	)
	await page.eval(`(() => { window.scrollTo(0, 0); return true })()`)
	await page.settle()
}

/**
 * The four facts, on one shot. `who` names the session so a red run says which
 * wall failed ("owner" or "member"), and every failure is collected rather
 * than thrown at the first — a report of the whole wall is worth more than the
 * first thing wrong with it.
 */
function hold(shot, size, who, bad) {
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${who}.${what} — ${said}`)
	}

	// ── every registered gear is drawn ─────────────────────────────────
	const drawn = shot.gears.map((g) => String(g.name || "").toLowerCase()).sort()
	add(
		"every_gear",
		drawn.join(",") === EXPECTED.join(","),
		`the wall carries [${drawn.join(", ")}], the registry names [${EXPECTED.join(", ")}]`,
	)

	// ── the whole circle is inside the box that was solved ─────────────
	const box = shot.wall
	add("gears_inside", !!box, "no .gears-box on home")
	if (box) {
		const out = shot.gears.filter(
			(g) =>
				!g.centre ||
				!g.r ||
				g.centre.x - g.r < box.x - 0.5 ||
				g.centre.x + g.r > box.right + 0.5 ||
				g.centre.y - g.r < box.y - 0.5 ||
				g.centre.y + g.r > box.bottom + 0.5,
		)
		add(
			"gears_inside",
			out.length === 0,
			`${out.length} outside ${box.w}x${box.h} at ${box.x},${box.y}: ` +
				out
					.map(
						(g) =>
							`${g.name} centre ${g.centre?.x},${g.centre?.y} r ${g.r}` +
							(g.centre && g.r
								? ` (${(g.centre.x - g.r).toFixed(1)}…${(g.centre.x + g.r).toFixed(1)} x, ` +
									`${(g.centre.y - g.r).toFixed(1)}…${(g.centre.y + g.r).toFixed(1)} y)`
								: ""),
					)
					.join("; "),
		)
	}

	// ── no two labels overlap ──────────────────────────────────────────
	const no_label = shot.gears.filter((g) => !g.label || g.label.w <= 0 || g.label.h <= 0)
	add(
		"labels_apart",
		no_label.length === 0,
		`no readable label on [${no_label.map((g) => g.name).join(", ")}]`,
	)
	const clashes = []
	const gs = shot.gears.filter((g) => g.label)
	for (let i = 0; i < gs.length; i++)
		for (let j = i + 1; j < gs.length; j++) {
			const a = gs[i].label
			const b = gs[j].label
			const w = Math.min(a.right, b.right) - Math.max(a.x, b.x)
			const h = Math.min(a.bottom, b.bottom) - Math.max(a.y, b.y)
			if (w > 0.5 && h > 0.5)
				clashes.push(`${gs[i].name}×${gs[j].name} by ${w.toFixed(1)}x${h.toFixed(1)}`)
		}
	add("labels_apart", clashes.length === 0, clashes.join("; "))

	// ── a hand lands on every gear ─────────────────────────────────────
	const unreachable = shot.gears.filter(
		(g) => g.pointer === "none" || !g.tap?.in || !g.tap_label?.in,
	)
	add(
		"tap_reachable",
		unreachable.length === 0,
		unreachable
			.map(
				(g) =>
					`${g.name} pointer ${g.pointer}, centre hits ${g.tap?.el ?? "nothing"} ` +
					`(own ${!!g.tap?.in}), label hits ${g.tap_label?.el ?? "nothing"} (own ${!!g.tap_label?.in})`,
			)
			.join("; "),
	)

	console.log(
		`[pixels]     ${who}-${size.name}: ${shot.gears.length} gears in ${box ? `${box.w}x${box.h}` : "–"}: ` +
			shot.gears
				.map((g) => `${g.name}@${g.centre?.x},${g.centre?.y} r${g.r}`)
				.join(" | "),
	)
	console.log(
		`[pixels]     ${who}-${size.name}: labels ` +
			shot.gears.map((g) => `${g.name}(${g.label?.w}x${g.label?.h})`).join(" | "),
	)
}

export async function drive_home(flow, page, size, shoot, ctx = {}) {
	if (flow !== "home-gears") throw new Error(`no home walk named ${flow}`)
	const base = ctx.base
	if (!base) throw new Error("home-gears needs the stack's base url")
	const token = ctx.token
	if (!token) throw new Error("home-gears needs the lane's session token")
	const bad = []

	await page.set_viewport(size)

	// ── the owner's wall: every island this box has ────────────────────
	await session(page, base, token)
	await wall(page, base)
	const owner = await shoot("wall", size)
	hold(owner, size, "owner", bad)

	// ── …and the same wall behind a member's eyes ─────────────────────
	// This is the regression the owner found: a gear that is claim-gated must
	// still be a room on the wall, or it is indistinguishable from a lost one.
	const member = await member_session(base, token)
	if (member) {
		await session(page, base, member)
		await wall(page, base)
		const theirs = await shoot("wall-member", size)
		hold(theirs, size, "member", bad)
		// leave the page on the lane's own session for the next size
		await session(page, base, token)
	} else {
		console.log(
			`[pixels]     member-${size.name}: skipped — this run could not make an account on the box`,
		)
	}

	for (const failure of bad) console.log(`[pixels]   ✗ home-gears ${size.name}: ${failure}`)
	if (bad.length)
		throw new Error(
			`home-gears ${size.name}: ${bad.length} wall fact(s) failed:\n  - ${bad.join("\n  - ")}`,
		)
}
