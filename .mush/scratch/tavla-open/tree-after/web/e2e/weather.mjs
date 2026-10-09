/**
 * The weather dial, in the harness's hands: a bad uplink as a scenario step,
 * not a mock (docs/net_testing.md, instrument 2).
 *
 * `stack up --weather` puts a tcima shim in front of nginx; a shell pointed
 * at the shim's door lives on whatever link the test dials up — latency,
 * loss, silence, flapping — while the direct door stays clear for a second
 * pair of eyes. The dial is the shim's own control API: `POST /link/door`
 * with `{both | to_upstream | to_client: <profile name | explicit fields>}`,
 * profiles by name (`clear`, `rain`, `storm`, `silent`, `refuse`, `flap`) or
 * explicit fields for a test that needs one number (tcima/src/lib.rs,
 * `Weather` / `Patch`).
 *
 * `test app` (scripts/test.nu) exports `E2E_WEATHER_CONTROL`; the link is
 * named `door` in stack.nu's config. `weather_set control link body` is the
 * same move for a human at a nu shell.
 */
import assert from "node:assert/strict"

const CONTROL = process.env.E2E_WEATHER_CONTROL
const LINK = "door"

const control_url = (path) => {
	if (!CONTROL) throw new Error("E2E_WEATHER_CONTROL must name the shim's control port")
	return `http://127.0.0.1:${CONTROL}${path}`
}

/** A body reads once, and an assertion message builds eagerly — so text first */
const body_of = async (r) => {
	const text = await r.text()
	assert.equal(r.status, 200, `the shim answers: ${r.status} ${text}`)
	return JSON.parse(text)
}

/** Every link's live state, the way `GET /links` tells it. */
export const weather_read = async () => body_of(await fetch(control_url("/links")))

/**
 * Sets the door's weather and reads it back before returning: a scenario
 * must never run believing weather the shim isn't actually wearing. `body`
 * is any subset of `{both, to_upstream, to_client}`, passed through
 * untranslated; the reply renders each direction as the profile name when
 * it spells one exactly, the explicit fields otherwise.
 */
export const weather_set = async (body) => {
	const r = await fetch(control_url(`/link/${LINK}`), {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify(body),
	})
	const state = await body_of(r)
	const want = (spec) => (typeof spec === "string" ? spec : undefined)
	for (const dir of ["to_upstream", "to_client"]) {
		const asked = want(body[dir] ?? body.both)
		if (asked) assert.equal(state[dir], asked, `${dir} reads back as asked`)
	}
	return state
}

/** Both directions of a named sky — `storm`, `silent`, `flap`… */
export const weather_both = (profile) => weather_set({ both: profile })

/** …and back to the perfect link the lane was born on. */
export const weather_clear = () => weather_set({ both: "clear" })
