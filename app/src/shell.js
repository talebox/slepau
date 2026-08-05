/**
 * The shell's screen: node address -> login -> done.
 *
 * Talks to the core through `window.__talebox__` (the same bridge the SPAs
 * get, injected by `src-tauri/src/lib.rs`), so there is exactly one way into
 * the core from a webview.
 *
 * Two behaviours worth knowing:
 *   - configured *and* signed in, opened at `/` -> straight to the notes app.
 *     Members never type any of this again.
 *   - opened at `/login` (which is where the honesty widget's "Signed out —
 *     tap to sync" sends you, and which Tauri's asset fallback resolves to
 *     this page) -> the sign-in form, never a redirect back to the notes.
 *     Otherwise a stale token would bounce the app between the two forever.
 */
;(() => {
	const bridge = globalThis.__talebox__
	const el = (id) => document.getElementById(id)
	const steps = {
		node: el("step-node"),
		login: el("step-login"),
		ready: el("step-ready"),
	}
	const error_box = el("error")
	const status_box = el("status")
	/** The signed-out tap lands here; so does any path we don't serve */
	const arrived_at_login = location.pathname.replace(/\/$/, "") === "/login"
	/** `#stay` keeps the shell up even when it could hand over to the notes */
	const stay = location.hash.includes("stay") || arrived_at_login

	let state
	let step = "node"
	let handed_over = false

	const invoke = (cmd, args) =>
		bridge
			? bridge.invoke(cmd, args)
			: Promise.reject("This page only works inside the Talebox app")

	const show_error = (reason) => {
		// Verbatim: `conn::login` and the node answer in sentences, and
		// rewording them would only lose information
		error_box.textContent = reason == null ? "" : String(reason)
		error_box.hidden = !error_box.textContent
	}

	const STATUS = {
		ok: ["Home ✓", "ok"],
		syncing: ["Syncing…", ""],
		offline: ["Offline — your writes are saved here", "bad"],
		signed_out: ["Signed out — sign in to sync", "bad"],
	}
	const render_status = (pending) => {
		if (!pending) return
		const [label, tone] = STATUS[pending.state] ?? STATUS.offline
		const queued = pending.count
			? ` · ${pending.count} waiting to send`
			: ""
		status_box.textContent = label + queued
		status_box.className = `status ${tone}`
	}

	const render = () => {
		const { node, signed_in } = state?.node ?? {}
		step = !node ? "node" : !signed_in || arrived_at_login ? "login" : "ready"
		for (const [name, section] of Object.entries(steps))
			section.hidden = name !== step
		for (const span of document.querySelectorAll(".node-name"))
			span.textContent = node ?? ""
		if (node) el("node").value = node
		render_status(state?.pending)

		// Configured, signed in, and nobody asked us to stay: hand over
		if (step === "ready" && !stay && !handed_over) {
			handed_over = true
			open_notes()
		}
	}

	const refresh = () =>
		invoke("shell_state").then((v) => {
			state = v
			render()
		}, show_error)

	/**
	 * The notes app, at the URL layout the browser uses (see
	 * `config/nginx/sites/monolithic.conf`): chunk's router computes its
	 * basepath from the path, so `/chunk/app` is the address it expects.
	 */
	const open_notes = () => {
		location.href = "/chunk/app"
	}

	const busy = (form, on) => {
		for (const b of form.querySelectorAll("button")) b.disabled = on
	}

	el("form-node").addEventListener("submit", (e) => {
		e.preventDefault()
		show_error()
		const form = e.target
		busy(form, true)
		invoke("node_set", { node: el("node").value }).then(
			() => {
				busy(form, false)
				// A new address means a new login, even if we held a token
				refresh()
			},
			(reason) => {
				busy(form, false)
				show_error(reason)
			}
		)
	})

	el("form-login").addEventListener("submit", (e) => {
		e.preventDefault()
		show_error()
		const form = e.target
		busy(form, true)
		invoke("login", { user: el("user").value, pass: el("pass").value }).then(
			() => {
				busy(form, false)
				el("pass").value = ""
				// A fresh token: hand over even if we arrived at /login
				invoke("shell_state").then((v) => {
					state = v
					handed_over = true
					render()
					open_notes()
				}, show_error)
			},
			(reason) => {
				busy(form, false)
				show_error(reason)
			}
		)
	})

	document.addEventListener("click", (e) => {
		const action = e.target?.dataset?.action
		if (!action) return
		show_error()
		if (action === "open-notes") open_notes()
		if (action === "sign-out")
			invoke("logout").then((node) => {
				state = { ...state, node }
				handed_over = true // don't bounce back into the notes
				render()
			}, show_error)
		if (action === "change-node") {
			// The queue for the current node stays on disk; journals are per
			// node, so nothing is lost by pointing somewhere else
			state = { ...state, node: { node: null, signed_in: false } }
			step = "node"
			render()
		}
	})

	if (bridge) {
		bridge.on_pending((pending) => {
			state = { ...state, pending }
			render_status(pending)
		})
	} else {
		show_error("This page only works inside the Talebox app")
	}
	refresh()
})()
