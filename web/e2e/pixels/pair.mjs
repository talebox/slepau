#!/usr/bin/env node
/**
 * **`--flow vidni-pair` — a screen onboards itself** (`docs/vidni.md` §7.9).
 *
 * The owner's complaint: *"when I install the app on the google tv how exactly
 * am I to log in … I'm gonna be hit with a paste the link which is almost
 * impossible through a remote … we didn't think about this did we"*. This
 * walk is that room, end to end, on a real stack:
 *
 *   pairing   a fresh profile with **no session** and `touchscreen: none`
 *             draws the pairing pose — six characters big and a QR, no gear,
 *             no island. The code is on the box's own alphabet, legible
 *             across a room, and the QR is the helper the auth invites use.
 *   reroll    left past its 60 s, the screen draws a **new** code; the old one
 *             is now refused by the box in a sentence.
 *   expired   a hand types the old code and is refused — 403, a sentence,
 *             never a 500 — and the screenshot shows the sentence on the hand.
 *   wrong     the same hand types a code that never existed: the same shape of
 *             refusal. **These two are the red proofs**: the predicate that
 *             calls an answer a refusal is also run against a *live* code and
 *             must answer `null`, so a green line here is not a constant.
 *   paired    the hand types the live code, the box enrols the screen's own
 *             key and holds a session; the screen's next poll collects it,
 *             the cookie is a login's, and the page reloads into the gear —
 *             `/auth/user` says the member, `body[data-vidni]` is back.
 *   forgotten the hand's Screens row gains **Forget this screen**: the roster
 *             drops that key, and the screen's next request is nobody's, so it
 *             is back at the pairing pose — while the hand stays signed in.
 *
 * **The clock is the box's 60 s, and this walk spends it.** The expired proof
 * is not a mocked clock: the screen is left on the wall until its code really
 * dies and a new one is drawn, which is the one road that proves both the TTL
 * and the re-mint a person's living room depends on.
 *
 * **The two doors, and why there is no third.** The screen's door is the pose
 * itself: a page with `talebox:pose = "screen"` and no session draws
 * `Pair.svelte`'s six characters and QR (`[data-pair]`, `[data-pair-code]`,
 * `[data-pair-qr]`). The hand's door is **`/app/auth/fed`, `Federation.svelte`'s
 * family page** — the six-character field (`[data-fed-pair-input]`), its
 * `Approve` (`[data-fed-pair-approve]`), the sentence under them
 * (`[data-fed-pair-said]`), and the roster of screens this hand admitted
 * (`[data-fed-screen]`, `[data-fed-forget]`). That is the only hand door that
 * carries any of them: pairing left the cast card for this page
 * (`cast.test.js`, *"pairing left the card for the family page"*), so the card
 * has no `data-cast-pair` to press — the family page is not one of two ways in,
 * it is the way in.
 *
 * The hand is a second page and a real member (`ctx.token`, the lane's own
 * login); it signs with an Ed25519 key the page mints and enrols through the
 * existing `/auth/user/device` door. Nothing here writes a pending row or a
 * session behind the UI.
 */
import { mkdirSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { CODE_RE } from "../../apps/talebox/pair.js"
import { open_page } from "./cdp.mjs"

/** The flow this module drives; `shoot.mjs` dispatches on the name. */
export const PAIR_FLOWS = ["vidni-pair"]

/** The pose's and the hand's own elements, measured into `measurements.json`. */
export const PAIR_NAMED = [
	".pair",
	"[data-pair-code]",
	"[data-pair-qr]",
	"[data-pair-qr] svg",
	"[data-pair-hint]",
	"[data-pair-said]",
	"[data-fed-pair-input]",
	"[data-fed-pair-approve]",
	"[data-fed-pair-said]",
	"[data-fed-screen]",
	"[data-fed-forget]",
]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

async function wait_for(page, expression, what, timeout = 30000) {
	try {
		return await page.waitFor(expression, what, timeout)
	} catch (e) {
		const seen = await page.eval(`document.body.innerText.slice(0, 700)`).catch(() => "(no body)")
		throw new Error(`${e.message}\n--- what the page said:\n${seen}`)
	}
}

/** **The lane's one boot**: a page as a device of its own — the pose word (a
 *  screen, or explicitly a hand) and the name a cue is addressed to, before
 *  the bundle boots. `vidni.mjs`, `echo.mjs` and `rilti.mjs` import it from
 *  here — this walk is the copy that kept `pair:key`, so it is the survivor.
 *
 *  **The word is always written** — `localStorage` is one origin's, so the
 *  screen page's `screen` would otherwise be inherited by every later page
 *  that is a hand.
 *
 *  `paired: true` is a paired screen's: its device id is **its key's proquint**
 *  (`Pair.svelte`, `pair.js::device_name`) — the name the roster knows and
 *  *Forget this screen* resolves — so once a key is kept the lane's word must
 *  not overwrite it on the reload that follows pairing. The word is only this
 *  walk's name for the first, unpaired load. */
export async function be(page, { device, screen = false, paired = false }) {
	const name = paired
		? `if (!localStorage.getItem("talebox:pair:key")) localStorage.setItem("talebox:device", ${JSON.stringify(device)});`
		: `localStorage.setItem("talebox:device", ${JSON.stringify(device)});`
	return page.cmd("Page.addScriptToEvaluateOnNewDocument", {
		source: `try {
			localStorage.setItem("talebox:pose", ${JSON.stringify(screen ? "screen" : "hand")});
			${name}
		} catch (e) {}`,
	})
}

/** The same device, **without writing the origin's keys**: a page whose
 *  `getItem` answers the pose word and the device name it is given, and keeps
 *  nothing — so a hand page of the same origin stays a hand, and the page may
 *  boot as one pose and reload as another. */
export async function be_virtual(page, { device, screen = false }) {
	const word = JSON.stringify(screen ? "screen" : "hand")
	await page.cmd("Page.addScriptToEvaluateOnNewDocument", {
		source: `(() => {
			const from = Storage.prototype.getItem
			Storage.prototype.getItem = function (key) {
				if (key === "talebox:pose") return ${word}
				if (key === "talebox:device") return ${JSON.stringify(device)}
				return from.call(this, key)
			}
		})()`,
	})
}

const unbe = (page, boot) =>
	boot?.identifier
		? page.cmd("Page.removeScriptToEvaluateOnNewDocument", { identifier: boot.identifier }).catch(() => {})
		: Promise.resolve()

/** The pairing pose, as a checkpoint reads it. */
const PAIR = `(() => {
	const el = document.querySelector("[data-pair]")
	// The probe is read after pairing too, when the pose is gone — so the gear
	// and the stage are answered either way.
	const stage = () => ({ gear: !!document.querySelector(".vidni svg.gear"), vidni: !!document.querySelector(".vidni") })
	if (!el) return { up: false, code: "", ...stage() }
	const code = el.querySelector("[data-pair-code]")
	const qr = el.querySelector("[data-pair-qr]")
	const svg = qr?.querySelector("svg")
	const cs = code ? getComputedStyle(code) : null
	const box = (e) => {
		if (!e) return null
		const r = e.getBoundingClientRect()
		return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height), right: Math.round(r.right), bottom: Math.round(r.bottom) }
	}
	return {
		up: true,
		code: code?.textContent.trim() ?? "",
		code_box: box(code),
		font: cs ? parseFloat(cs.fontSize) : 0,
		weight: cs?.fontWeight ?? "",
		qr: box(qr),
		qr_svg: !!svg,
		qr_chars: svg ? svg.outerHTML.length : 0,
		hint: el.querySelector("[data-pair-hint]")?.textContent.trim() ?? "",
		said: el.querySelector("[data-pair-said]")?.textContent.trim() ?? "",
		ground: getComputedStyle(el).backgroundColor,
		island: getComputedStyle(document.getElementById("island")).display,
		...stage(),
		viewport: { w: innerWidth, h: innerHeight },
	}
})()`

/** The hand's pairing sentence / input, as a checkpoint reads them — the family
 *  page now owns the one-time act (`docs/vidni.md` §7.9, §7.13). */
const HAND = `(() => {
	const input = document.querySelector("[data-fed-pair-input]")
	const said = document.querySelector("[data-fed-pair-said]")
	return {
		open: !!input,
		input: input ? input.value : null,
		said: said?.textContent.trim() ?? "",
		rows: [...document.querySelectorAll("[data-fed-screen]")].map((r) => r.dataset.fedScreen),
	}
})()`

/** The page's session, asked the way the app asks it. */
const SESSION = `(async () => {
	const r = await fetch("/auth/user", { credentials: "same-origin" })
	const claims = await r.json()
	return { status: r.status, user: claims?.user ?? "" }
})()`

/** A fetch from inside the page — so the hand's own cookie and origin are the
 *  ones under test, and a refusal is the bytes a person would see. */
function ask(page, method, path, body) {
	const init = body === undefined
		? `{ method: ${JSON.stringify(method)}, credentials: "same-origin" }`
		: `{ method: ${JSON.stringify(method)}, credentials: "same-origin", headers: { "content-type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} }`
	return page.eval(`(async () => {
		const r = await fetch(${JSON.stringify(path)}, ${init})
		const text = await r.text()
		return { status: r.status, text }
	})()`)
}

/**
 * **The refusal predicate** — a 403 whose body is the door's plain sentence,
 * not the gate's `"AuthError"` and not a serde blob. The red proof below runs
 * it against a live code's `200`, where it must answer `null`.
 */
function refusal(answer) {
	const text = String(answer?.text ?? "").trim()
	if (answer?.status !== 403 || !text) return null
	if (text.startsWith("{") || text.startsWith('"') || text.startsWith("[")) return null
	return text
}

/** **Open the family page**, and the six-character field** — the one-time act
 *  lives beside the invite link and the family record now (`Federation.svelte`),
 *  not on the hand's cast card. */
async function open_pairing(hand, base) {
	if (!(await hand.eval(`location.href.startsWith(${JSON.stringify(`${base}/app/auth/fed`)})`))) {
		await hand.goto(`${base}/app/auth/fed`)
	}
	await wait_for(hand, `!!document.querySelector("[data-fed-pair-input]")`, "the family page's pair field")
}

/** Type a code into the hand's field, as a person would (input event and all). */
async function type_code(hand, code) {
	await hand.eval(`(() => {
		const el = document.querySelector("[data-fed-pair-input]")
		el.focus()
		el.value = ${JSON.stringify(code)}
		el.dispatchEvent(new Event("input", { bubbles: true }))
		return el.value
	})()`)
}

/** Approve, and wait for the box's sentence to change (a fresh answer). */
async function approve(hand, code) {
	const before = await hand.eval(`document.querySelector("[data-fed-pair-said]")?.textContent.trim() ?? ""`)
	await type_code(hand, code)
	await hand.click("[data-fed-pair-approve]")
	await wait_for(
		hand,
		`(() => {
			const el = document.querySelector("[data-fed-pair-said]")
			const said = el?.textContent.trim() ?? ""
			return !!said && said !== ${JSON.stringify(before)}
		})()`,
		`an answer to pairing ${code}`,
		40000,
	)
	return hand.eval(`document.querySelector("[data-fed-pair-said]")?.textContent.trim() ?? ""`)
}

/** A PNG of the hand — the surface a refusal sentence lives on. */
async function hand_shot(hand, page, out, name, size) {
	await hand.cmd("Page.bringToFront")
	await hand.settle()
	const png = await hand.screenshot()
	mkdirSync(join(out, "vidni-pair"), { recursive: true })
	writeFileSync(join(out, "vidni-pair", `${name}-${size.name}.png`), png)
	await page.cmd("Page.bringToFront")
	return png.length
}

/** One size's walk. */
export async function drive_pair(flow, page, size, shoot, ctx = {}) {
	if (flow !== "vidni-pair") throw new Error(`no pairing walk named ${flow}`)
	const base = ctx.base
	if (!base) throw new Error("vidni-pair needs the stack's base url")
	if (!ctx.browser) throw new Error("vidni-pair needs the browser (a hand is a second page)")
	const evidence = ctx.evidence ?? (() => {})
	const mark = ctx.mark ?? (() => {})
	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}
	const fail = () => {
		if (bad.length) throw new Error(`vidni-pair, ${size.name}:\n  - ${bad.join("\n  - ")}`)
	}
	const SCREEN_DEVICE = `nunup-${size.width > 1700 ? "batun" : "batum"}-${size.width}`
	const HAND_DEVICE = `hahad-${size.width > 1700 ? "bodop" : "bodok"}-${size.width}`

	// **A fresh profile with no session.** The lane's login is the *hand's*;
	// the screen must reach `/app` as nobody, so the cookie is removed from
	// this browser before its first load (the hand gets it back by name).
	await page.cmd("Network.deleteCookies", { name: "auth", url: `${base}/` }).catch(() => {})
	await page.set_viewport(size)
	await page.cmd("Network.setCacheDisabled", { cacheDisabled: true })
	const boot = await be(page, { device: SCREEN_DEVICE, screen: true, paired: true })
	await page.goto(`${base}/app`)
	await page.cmd("Page.bringToFront")
	await wait_for(page, `!!document.querySelector("[data-pair]")`, "the pairing pose")
	await page.settle()

	// ── pairing: six characters, a QR, and no gear ─────────────────────
	mark("pairing")
	const first = await page.eval(PAIR)
	const session = await page.eval(SESSION)
	add("a_screen_with_no_session_draws_the_pairing_pose", first.up, "no [data-pair]")
	add("the_code_is_six_unambiguous_characters", CODE_RE.test(first.code), `code "${first.code}"`)
	add(
		"the_code_is_legible_across_a_room",
		first.font >= 48 && first.code_box?.w > 0 && first.code_box.w <= first.viewport.w,
		`font ${first.font}px, box ${JSON.stringify(first.code_box)} in ${first.viewport.w}x${first.viewport.h}`,
	)
	add(
		"the_qr_is_drawn_by_the_house_helper",
		first.qr_svg && first.qr_chars > 100,
		`svg ${first.qr_svg}, ${first.qr_chars} chars`,
	)
	const qr_side = first.qr ? Math.min(first.qr.w, first.qr.h) : 0
	add(
		"the_qr_is_a_square_a_camera_can_find",
		qr_side >= Math.min(90, first.viewport.w * 0.2) &&
			Math.abs((first.qr?.w ?? 0) - (first.qr?.h ?? 0)) <= 2,
		`${first.qr?.w}x${first.qr?.h}`,
	)
	add("the_hint_names_the_hand_door", /Pair a screen/i.test(first.hint), `hint "${first.hint}"`)
	add("no_island", first.island === "none", `#island display ${first.island}`)
	add("no_gear_and_no_stage", !first.gear && !first.vidni, `gear ${first.gear}, vidni ${first.vidni}`)
	add("the_room_is_black", /rgb\(0, 0, 0\)|#000/.test(first.ground), `ground ${first.ground}`)
	add("the_screen_is_nobody", session.status === 200 && session.user === "public", `session ${session.user}`)
	await shoot("pairing", size)
	evidence(`pairing-${size.name}`, {
		code: first.code,
		font_px: first.font,
		code_box: first.code_box,
		qr: first.qr,
		hint: first.hint,
		ground: first.ground,
		session: session.user,
	})
	console.log(
		`[pixels]   vidni-pair pairing ${size.name}: code ${first.code} at ${first.font}px, ` +
			`QR ${first.qr?.w}x${first.qr?.h}, session "${session.user}"`,
	)

	const old = first.code
	const old_expires = await page.eval(
		`JSON.parse(localStorage.getItem("talebox:pair") || "null")?.expires ?? 0`,
	)

	// ── reroll: the 60 s is the box's, and a wall screen keeps pairing ──
	mark("reroll")
	const second = await wait_for(
		page,
		`(() => {
			const el = document.querySelector("[data-pair-code]")
			return el && el.textContent.trim() !== ${JSON.stringify(old)} ? el.textContent.trim() : ""
		})()`,
		"a re-minted code after the old one expired",
		75_000,
	)
	const reroll = await page.eval(PAIR)
	const new_expires = await page.eval(
		`JSON.parse(localStorage.getItem("talebox:pair") || "null")?.expires ?? 0`,
	)
	add("the_screen_draws_a_new_code_when_the_old_one_dies", CODE_RE.test(second) && second !== old, `${old} → ${second}`)
	add(
		"the_new_code_has_a_new_life",
		reroll.up && Number(new_expires) > Number(old_expires),
		`old expiry ${old_expires} → ${new_expires}`,
	)
	await shoot("reroll", size)
	evidence(`reroll-${size.name}`, { old, new: second, old_expires })

	// ── the hand: a member, a second page, and the same box ─────────────
	const hand = ctx.browser ? await open_page(ctx.browser, { context: true }) : null
	if (!hand) throw new Error("no second page for the hand")
	const hand_cookie = async () =>
		hand.cmd("Network.setCookie", {
			name: "auth",
			value: ctx.token,
			url: `${base}/`,
			path: "/",
			secure: false,
		})
	await hand.set_viewport(size)
	await hand.cmd("Network.setCacheDisabled", { cacheDisabled: true })
	const hboot = await be(hand, { device: HAND_DEVICE })
	await hand_cookie()
	// **the family page owns the one-time act** (`docs/vidni.md` §7.9, §7.13)
	await hand.goto(`${base}/app/auth/fed`)
	await wait_for(hand, `!!document.querySelector("[data-fed-pair-input]")`, "the family page's pair field")
	await open_pairing(hand, base)

	// **The expired refusal, and its red proof.** The old code is really dead.
	const expired_ui = await approve(hand, old)
	const expired_api = await ask(hand, "POST", `/auth/pair/${old}/approve`, {
		at: Date.now(),
		by: "00".repeat(32),
		sig: "00".repeat(64),
	})
	const expired_sentence = refusal(expired_api)
	const good = await ask(hand, "GET", `/auth/pair/${second}`)
	add(
		"an_expired_code_is_refused_in_a_sentence",
		/expired/i.test(expired_ui) && !!expired_sentence && /expired/i.test(expired_sentence),
		`ui "${expired_ui}", api ${expired_api.status} "${expired_api.text.slice(0, 120)}"`,
	)
	add(
		"the_expired_refusal_is_not_a_500",
		expired_api.status === 403,
		`status ${expired_api.status}`,
	)
	// **The red proof**: the same predicate must not call a live code a refusal.
	add(
		"the_refusal_predicate_does_not_fire_on_a_live_code",
		refusal(good) === null && good.status === 200,
		`live GET ${good.status}, predicate ${JSON.stringify(refusal(good))}`,
	)
	await hand_shot(hand, page, ctx.out, "expired", size)
	evidence(`expired-${size.name}`, {
		ui: expired_ui,
		status: expired_api.status,
		sentence: expired_sentence,
		live_status: good.status,
		live_predicate: refusal(good),
	})
	console.log(
		`[pixels]   vidni-pair expired ${size.name}: ${expired_api.status} "${expired_sentence}"; ` +
			`live code ${good.status} is not a refusal`,
	)

	// **A code that never existed**, the same shape of no.
	const wrong_ui = await approve(hand, "ZZZZZZ")
	const wrong_api = await ask(hand, "POST", "/auth/pair/ZZZZZZ/approve", {
		at: Date.now(),
		by: "00".repeat(32),
		sig: "00".repeat(64),
	})
	const wrong_sentence = refusal(wrong_api)
	add(
		"an_unknown_code_is_refused_in_a_sentence",
		/isn't on this box/i.test(wrong_ui) &&
			!!wrong_sentence &&
			/isn't on this box/i.test(wrong_sentence),
		`ui "${wrong_ui}", api ${wrong_api.status} "${wrong_api.text.slice(0, 120)}"`,
	)
	add("the_unknown_refusal_is_not_a_500", wrong_api.status === 403, `status ${wrong_api.status}`)
	await hand_shot(hand, page, ctx.out, "wrong-code", size)
	evidence(`wrong-code-${size.name}`, {
		ui: wrong_ui,
		status: wrong_api.status,
		sentence: wrong_sentence,
	})
	console.log(`[pixels]   vidni-pair wrong ${size.name}: ${wrong_api.status} "${wrong_sentence}"`)

	// ── the hand closes the loop ────────────────────────────────────────
	mark("paired")
	await approve(hand, second)
	const hand_after = await hand.eval(HAND)
	add("the_hand_says_the_screen_is_paired", /paired/i.test(hand_after.said), `said "${hand_after.said}"`)

	// The screen's next poll collects the session; the box's cookie is a
	// login's, so the page reloads into the ordinary pose.
	await wait_for(page, `!!document.querySelector(".vidni svg.gear")`, "the screen's gear after pairing", 40_000)
	await page.settle()
	const paired = await page.eval(SESSION)
	const stage = await page.eval(PAIR)
	add("the_screen_holds_a_session", paired.status === 200 && paired.user === "alice", `session "${paired.user}"`)
	add("the_pairing_pose_is_gone", !stage.up && stage.gear, `pair ${stage.up}, gear ${stage.gear}`)
	await shoot("paired", size)
	evidence(`paired-${size.name}`, { user: paired.user, gear: stage.gear, pair: stage.up })
	console.log(`[pixels]   vidni-pair paired ${size.name}: session "${paired.user}", the gear is back`)

	// **The roster** is the hand's own record of what it admitted (§7.9), listed
	// beside the invite link: the screen's name, its key's short form, when it was
	// admitted — and *Forget*.
	await wait_for(
		hand,
		`!!document.querySelector("[data-fed-forget]")`,
		"the paired screen's row in the family page's roster",
		20_000,
	)
	const row = await hand.eval(`document.querySelector("[data-fed-forget]").closest("[data-fed-screen]").dataset.fedScreen`)
	await hand_shot(hand, page, ctx.out, "forget-door", size)
	await hand.click("[data-fed-forget]")
	await wait_for(
		hand,
		`/forgotten/i.test(document.querySelector("[data-fed-pair-said]")?.textContent ?? "")`,
		"the forget's answer",
		20_000,
	)
	const forgot_said = await hand.eval(`document.querySelector("[data-fed-pair-said]").textContent.trim()`)
	const roster_after = await hand.eval(`document.querySelectorAll("[data-fed-screen]").length`)
	add(
		"the_roster_forgets_the_screen_it_admitted",
		roster_after === 0,
		`the roster holds ${roster_after} row(s) after Forget`,
	)

	// **The screen's next request is nobody's.** A reload is that request made
	// visible: it lands on the pairing pose, and the hand that pressed Forget
	// is still signed in.
	mark("forgotten")
	await page.goto(`${base}/app`)
	await wait_for(page, `!!document.querySelector("[data-pair]")`, "the pairing pose after being forgotten")
	const revoked = await page.eval(SESSION)
	const back = await page.eval(PAIR)
	add("a_forgotten_screen_drops_back_to_pairing", back.up && CODE_RE.test(back.code), `pair ${back.up}, code ${back.code}`)
	add("the_forgotten_screen_is_nobody", revoked.user === "public", `session "${revoked.user}"`)
	add("the_hand_stays_signed_in", /forgotten/i.test(forgot_said), `said "${forgot_said}"`)
	await shoot("forgotten", size)
	evidence(`forgotten-${size.name}`, {
		device: row,
		forget_said: forgot_said,
		session: revoked.user,
		code: back.code,
	})
	console.log(
		`[pixels]   vidni-pair forgotten ${size.name}: ${row} forgotten; the screen is "${revoked.user}" ` +
			`and draws ${back.code}`,
	)

	await unbe(page, boot)
	await unbe(hand, hboot)
	await hand.cmd("Page.close").catch(() => {})
	if (hand.context)
		await ctx.browser.conn
			.send("Target.disposeBrowserContext", { browserContextId: hand.context })
			.catch(() => {})
	fail()
}

/** **The walk never hangs the lane** — one clock for the whole size, and a
 *  failure names the last step (`vidni.mjs`'s habit). */
export async function drive_vidni_pair(flow, page, size, shoot, ctx = {}) {
	let step = "start"
	const mark = (name) => {
		step = name
		console.log(`[pixels]   vidni-pair step ${name}`)
	}
	const walk = drive_pair(flow, page, size, shoot, { ...ctx, mark })
	const clock = new Promise((_, lose) => {
		const t = setTimeout(
			() => lose(new Error(`vidni-pair, ${size.name}: the walk hung at step '${step}'`)),
			9 * 60_000,
		)
		t.unref?.()
	})
	walk.then(
		() => clearTimeout(clock),
		() => clearTimeout(clock),
	)
	return Promise.race([walk, clock])
}
