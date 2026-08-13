import { fetch as bridge_fetch } from "../stores/bridge.ts"

/**
 * The shell's transport when one is hosting us, the browser's `fetch`
 * otherwise. Feature-detected once: with no bridge this *is* `fetch`, so the
 * guest door's behaviour is unchanged down to the call it makes.
 */
const transport = bridge_fetch ?? ((input, init?) => fetch(input, init))

/** 
 * Rejects with an "error string" if answer is not ok.
 * Otherwiser returns the response.
 */
export const fetchE = (input, _init: any = {}) => {
	const { query, ...init } = _init
	const _query = typeof query === 'object' ?
		Object.entries(query)
			// Remove all strings that are empty
			.filter(([k, v]) => (typeof v === 'boolean' || v))
			// Map to querystring
			.map(([key, value]) => encodeURIComponent(key) + '=' + encodeURIComponent(value)).join('&') :
		""

	return transport(input + (_query ? "?" + _query : ""), init)
		.then(v => Promise.all([Promise.resolve(v), v.ok ? Promise.resolve("") : v.text()]))
		.then(([v, body]) => v.ok ? Promise.resolve(v) : Promise.reject(`${v.status} ${body ? body : v.statusText}`))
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
 * `<img>`/`<video>` only ever report "error", but media answers `202 Accepted` +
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
 * media service can store the file's name on upload. `encodeURIComponent`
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
export const post_progress = (input, body, on_progress?) => {
	const headers = disposition_for(body)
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

