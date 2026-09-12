/**
 * The shell's screen: family key -> done.
 *
 * Talks to the core through `window.__talebox__` (the same bridge the SPAs
 * get, injected by `src-tauri/src/lib.rs`), so there is exactly one way into
 * the core from a webview.
 *
 * The shell's only job is first-run configuration (the family key, or the
 * invite blob an admin sent) and handing over to the Svelte SPAs for
 * everything else. Login, register, reset — all of it lives in the Svelte
 * `/login` app, which logs the core in through the bridge's `fetch` (the
 * bridge captures `Set-Cookie: auth=` responses, see `http::forward`).
 *
 * Never an address. `family_set` takes the 64-hex root key or
 * `{root, secret?, at?}` and boots the family's record from it; an invite's
 * `at` is the first box dialed. The families already held are listed in the
 * chrome's identity card (`web/common/comps/Identity.svelte`), which is also
 * the switch; this screen is the *add* door behind `#change-node`, and it
 * only ever holds the one family being set.
 *
 * Two behaviours worth knowing:
 *   - a family set *and* signed in, opened at `/` -> straight to the shell.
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
		family: el("step-node"),
		login: el("step-login"),
		ready: el("step-ready"),
	}
	const error_box = el("error")
	const status_box = el("status")
	/** The signed-out tap lands here; so does any path we don't serve */
	const arrived_at_login = location.pathname.replace(/\/$/, "") === "/login"
	/** `#stay` keeps the shell up even when it could hand over to the notes */
	const stay = location.hash.includes("stay") || arrived_at_login
	/**
	 * `/#change-node` is the SPA's way back to this screen: the account
	 * page's "Change instance" is a real page load that lands here asking
	 * for the key form — the same move as the change-family buttons below,
	 * and just as safe (journals are per family, nothing is lost). Consumed
	 * once and scrubbed from the URL, so a reload is an ordinary visit —
	 * the way back in if you change your mind.
	 */
	let asked_change_family = location.hash.includes("change-node")
	if (asked_change_family) history.replaceState(null, "", location.pathname)

	let state
	let handed_over = false

	const invoke = (cmd, args) =>
		bridge
			? bridge.invoke(cmd, args)
			: Promise.reject("This page only works inside the Talebox app")

	/**
	 * `index.html` is the app's own screen, written before the cutover — it
	 * still asks for an address. Key first means the words move with the
	 * behavior, here, so the two can't drift (`app/src/index.html` is the
	 * shell's static half and has no build step to update).
	 */
	const relabel = () => {
		const lead = steps.family?.querySelector(".lead")
		if (lead) lead.textContent = "Which Talebox is yours?"
		const label = steps.family?.querySelector("label")
		if (label) label.textContent = "Family key or invite"
		const input = el("node")
		if (input) {
			input.placeholder = "64 hex characters, or the invite JSON"
			input.type = "text"
			input.inputMode = "text"
		}
		const hint = steps.family?.querySelector(".hint")
		if (hint)
			hint.textContent =
				"The key or invite an admin sent you — never an address. You only type this once."
		const ready_lead = steps.ready?.querySelector(".lead")
		if (ready_lead?.firstChild && ready_lead.firstChild.nodeType === 3)
			ready_lead.firstChild.textContent = "Family: "
		for (const button of document.querySelectorAll(
			'button[data-action="change-node"]',
		))
			button.textContent = "Change family"
	}
	relabel()

	const show_error = (reason) => {
		// Verbatim: `family_set`'s refusals and the box answer in sentences,
		// and rewording them would only lose information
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
		const { root, name, at, signed_in } = state?.family ?? {}
		// A key with no dialable record yet is still the first-run screen:
		// the box to talk to comes from the record the key booted.
		const step =
			!root || !at ? "family" : !signed_in || arrived_at_login ? "login" : "ready"

		// Not signed in (or landed on /login): hand over to the Svelte login
		// app, which has Register/Reset/admin-checkbox — the shell doesn't
		// duplicate it. The bridge captures the `Set-Cookie: auth=` from
		// `/auth/login`, so the core is logged in by the time the SPA
		// redirects back to the notes.
		if (step === "login") {
			// Show the placeholder (with its "use a different family" link) in
			// case the key was wrong, then redirect to the Svelte login app.
			// `setTimeout` lets the section paint first.
			steps.login.hidden = false
			steps.family.hidden = true
			steps.ready.hidden = true
			setTimeout(() => {
				location.href = `/login?path=${encodeURIComponent(login_path())}`
			}, 100)
			return
		}

		for (const [name, section] of Object.entries(steps))
			section.hidden = name !== step
		for (const span of document.querySelectorAll(".node-name"))
			span.textContent = name ?? ""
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
			if (asked_change_family) {
				// Pretend no family is set for this render: the key form
				// shows, and the hand-over gate never fires. The core still
				// holds the old family until the form submits a new one.
				asked_change_family = false
				state = {
					...state,
					family: { root: null, name: null, at: null, signed_in: false },
				}
			}
			render()
		}, show_error)

	/**
	 * The shell, at the URL layout the browser uses (the front-door layout
	 * `scripts/nginx.nu` renders from `config/routes.toml`): `/app` is the
	 * whole machine — home, and the islands one segment deeper. Every router
	 * computes its basepath from the path, so this is the address they expect.
	 */
	const HOME = "/app"
	/**
	 * Reopening after Android killed the process should land where the member
	 * left off, not on the front page: the bridge remembers the last shell
	 * path (`talebox:last_path`) on every route change. The signed-in /
	 * configured gate has already run by the time this fires, so a remembered
	 * path is safe to honour — and anything that isn't the shell's falls back
	 * to home.
	 */
	const open_notes = () => {
		let path = HOME
		try {
			const last = localStorage.getItem("talebox:last_path")
			if (last && last.startsWith(HOME)) path = last
		} catch {}
		location.href = path
	}

	/**
	 * What to hand the login app as `?path=`.
	 *
	 * `?path=` is the complete redirect target — the login page uses it
	 * verbatim, with no prefix prepended. So we pass the full path to the
	 * shell, exactly as the browser would see it.
	 */
	const login_path = () => HOME

	const busy = (form, on) => {
		for (const b of form.querySelectorAll("button")) b.disabled = on
	}

	el("form-node").addEventListener("submit", (e) => {
		e.preventDefault()
		show_error()
		const form = e.target
		busy(form, true)
		// One string: the root key, or the invite blob. The core parses it —
		// shell.js never has to know an invite's shape, and a wrong paste is
		// refused in the core's own sentence.
		invoke("family_set", { spec: el("node").value }).then(
			() => {
				busy(form, false)
				refresh()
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
			invoke("logout").then((family) => {
				state = { ...state, family }
				handed_over = true // don't bounce back into the notes
				render()
			}, show_error)
		if (action === "change-node") {
			// The queue for the current family stays on disk; journals are
			// per family, so nothing is lost by pointing somewhere else
			state = {
				...state,
				family: { root: null, name: null, at: null, signed_in: false },
			}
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
