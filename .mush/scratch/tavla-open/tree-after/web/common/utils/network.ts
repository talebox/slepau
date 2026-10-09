import { fetch as bridge_fetch } from "../stores/bridge.ts"
import { report } from "../stores/chrome.js"

/**
 * What counts as "an action left the island" (docs/ui/chrome.md, the tick
 * contract): a save, a delete, an upload. The method is the honest test — it
 * is what the *server* uses to decide the same question — and it means a write
 * added to any island a year from now reports without anyone remembering to
 * wire it up.
 *
 * Reads are silent, which is the whole point: "everything is saved" is the
 * default fact of your life here and deserves zero pixels. A read expressed
 * as a POST because it carries a body — chunk's search is the one — passes
 * `quiet: true` and says so at the call site.
 */
const A_WRITE = /^(POST|PUT|PATCH|DELETE)$/i

/**
 * The shell's transport when one is hosting us, the browser's `fetch`
 * otherwise. Feature-detected once: with no bridge this *is* `fetch`, so the
 * guest door's behaviour is unchanged down to the call it makes.
 */
const transport = bridge_fetch ?? ((input, init?) => fetch(input, init))

/**
 * A door that answered "no", keeping what the wire said. The rejection is
 * still the sentence every caller already renders — `"<status> <body>"` —
 * and `String(e)`, interpolation and `.replace` read a `String` object
 * exactly as they read a plain string. It now carries the answer's
 * `status` and `headers` too: a `429` names its own wait in `retry-after` /
 * `x-ratelimit-after`, and nothing else on this side knows it (the pacing
 * in `web/apps/kurji/lanli.js` is the reader). A `String`, not an `Error`,
 * because the shape *is* the message.
 */
const refused = (sentence: string, v: Response) =>
	Object.assign(new String(sentence), { status: v.status, headers: v.headers })

/** 
 * Rejects with an "error string" if answer is not ok — with the answer's
 * `status`/`headers` attached (`refused` above). Otherwiser returns the
 * response.
 */
export const fetchE = (input, _init: any = {}) => {
	const { query, quiet, ...init } = _init
	const _query = typeof query === 'object' ?
		Object.entries(query)
			// Remove all strings that are empty
			.filter(([k, v]) => (typeof v === 'boolean' || v))
			// Map to querystring
			.map(([key, value]) => encodeURIComponent(key) + '=' + encodeURIComponent(value)).join('&') :
		""

	const answer = transport(input + (_query ? "?" + _query : ""), init)
		// A transport-level failure (offline, DNS, a bridge that threw) rejects
		// with an exception object, not a Response. Callers render our rejection
		// as text, so it becomes the same shape an HTTP error does: a sentence.
		.catch(e => Promise.reject(`Couldn't reach ${input}: ${e?.message ?? e}`))
		.then(v => Promise.all([Promise.resolve(v), v.ok ? Promise.resolve("") : v.text()]))
		.then(([v, body]) => v.ok ? Promise.resolve(v) : Promise.reject(refused(`${v.status} ${body ? body : v.statusText}`, v)))

	// Reported here rather than at each island's call sites: this is the one
	// door every write in the system already goes through, and a contract kept
	// in one place is a contract that can't be half-kept.
	return !quiet && A_WRITE.test(init.method ?? "GET") ? report(answer) : answer
}

export const fetchJson = (input, init: any = {}) =>
	fetchE(input, {
		method: "POST",
		...init,
		body: typeof init.body !== "string" ? JSON.stringify(init.body) : init.body,
		headers: { "content-type": "application/json", ...init.headers },
	})

/**
 * Asks a media URL whether a failure was really a "not yet".
 *
 * `<img>`/`<video>` only ever report "error", but kurji answers `202 Accepted` +
 * `Retry-After` for a build it predicts will take a while (rather than holding
 * the connection open for minutes). Resolves with seconds to wait, or
 * `undefined` when the failure is real.
 */
export const retry_after = (url: string) =>
	fetch(url, { method: "HEAD" })
		.then((r) =>
			r.status === 202
				? Math.min(Math.max(Number(r.headers.get("retry-after")) || 5, 1), 60)
				: undefined
		)
		.catch(() => undefined)

/**
 * Asks a media URL whether the bytes it serves are a stand-in — a smaller
 * rung handed out while the real one builds (`x-upgrade-eta`). Resolves with
 * seconds until the build should be done, or `undefined` when the answer was
 * already final.
 */
export const upgrade_eta = (url: string) =>
	fetch(url, { method: "HEAD" })
		.then((r) =>
			r.ok && r.headers.has("x-upgrade-eta")
				? Math.min(Math.max(Number(r.headers.get("x-upgrade-eta")) || 5, 1), 60)
				: undefined
		)
		.catch(() => undefined)

/**
 * The `filename*` (RFC 5987) value for a `Content-Disposition` header, so the
 * kurji can store the file's name on upload. `encodeURIComponent`
 * covers everything except `'` (a delimiter char), which we encode by hand.
 */
export const disposition_for = (body): Record<string, string> =>
	body?.name
		? {
			"Content-Disposition":
				"attachment; filename*=UTF-8''" +
				encodeURIComponent(body.name).replace(/'/g, "%27"),
		}
		: {}

/**
 * POSTs a body via XHR so upload progress can be reported.
 * Resolves with the parsed JSON body, rejects with an "error string".
 *
 * Inside the Talebox shell XHR is the wrong door: the global `fetch` patch
 * doesn't cover it, so it would go to the webview's own origin and get
 * `index.html` back with a cheerful 200. There it uses the bridge instead and
 * reports progress **once**, at the end — the IPC hands the core a whole body,
 * so a byte-by-byte curve would be an animation, not information.
 */
export const post_progress = (input, body, on_progress?, extra = {}) =>
	// An upload is an action leaving the island like any other — it just takes
	// its own door, because `fetch` cannot report progress.
	report(post_raw(input, body, on_progress, extra))

const post_raw = (input, body, on_progress?, extra = {}) => {
	const headers = { ...disposition_for(body), ...extra }
	if (bridge_fetch) return post_bridge(input, body, on_progress, headers)
	return new Promise((resolve, reject) => {
		const xhr = new XMLHttpRequest()
		xhr.open("POST", input)
		for (const [k, v] of Object.entries(headers)) xhr.setRequestHeader(k, v)
		if (on_progress)
			xhr.upload.onprogress = (e) => {
				if (e.lengthComputable) on_progress(e.loaded, e.total)
			}
		xhr.onload = () => {
			if (xhr.status >= 200 && xhr.status < 300) {
				try {
					resolve(JSON.parse(xhr.responseText))
				} catch {
					resolve(xhr.responseText)
				}
			} else {
				reject(`${xhr.status} ${xhr.responseText || xhr.statusText}`)
			}
		}
		xhr.onerror = () => reject("Network error")
		xhr.send(body)
	})
}

const post_bridge = async (input, body, on_progress?, headers = {}) => {
	const reply = await bridge_fetch(input, { method: "POST", body, headers })
	const text = await reply.text()
	if (!reply.ok) throw `${reply.status} ${text || reply.statusText}`
	const total = body?.size ?? body?.byteLength
	if (on_progress && total) on_progress(total, total)
	try {
		return JSON.parse(text)
	} catch {
		return text
	}
}

