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
 * Never a typed address. `family_set` takes the 64-hex root key, the invite
 * blob `{root, secret?, at}` (one address or a list), or the box's pair link
 * `https://<box>/pair?r=<hex>&a=<address>` — and boots the family's record
 * from it; a link or blob's addresses are the boxes dialed first. The families
 * already held are listed in the chrome's identity card
 * (`web/common/comps/Identity.svelte`), which is also the switch; this screen
 * is the *add* door behind `#change-node`, and it only ever holds the one
 * family being set.
 *
 * The first screen can also *scan*: where the device has a platform code
 * scanner (Android's own camera and ML Kit's on-device detector —
 * `commands::scan`), a Scan button fills the same field. A scan is a paste
 * with a camera, so it is never trusted here either: Continue still hands the
 * string to `family_set`, and the core's `Spec::parse` is the only thing that
 * reads it.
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

	// `index.html` is the shell's static half and has no build step to
	// update, so the words are here and the two can't drift: a key or a
	// link, never a typed address.
	const relabel = () => {
		const lead = steps.family?.querySelector(".lead")
		if (lead) lead.textContent = "Which Talebox is yours?"
		const label = steps.family?.querySelector("label")
		if (label) label.textContent = "Family key or invite"
		const input = el("node")
		if (input) {
			input.placeholder =
				"The invite link, the invite blob, or the 64-hex key"
			input.type = "text"
			input.inputMode = "text"
		}
		const hint = steps.family?.querySelector(".hint")
		if (hint)
			hint.textContent =
				"An invite link or the family key an admin sent you. A box " +
				"at home also needs its address — the invite link carries it. " +
				"You only type this once."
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

	// ── the boxes in this house ────────────────────────────────────────────
	//
	// **A television cannot type** (`docs/vidni.md` §7.9). Pairing by code
	// removed the login step, and this removes the *address* step: a fresh
	// install knows no family, so instead of asking a person to paste an
	// invite at a screen with no keyboard, the app asks the network — one UDP
	// probe (`nearby`, the core's own), and every box of this house answers
	// with its family's name, its root key and where to dial it.
	//
	// The list is a list and nothing more: a row is the same act as a paste
	// (`family_set` with `{root, at}`), and admission is still the pairing
	// code and a hand's signature. Where the host has no such seam — a
	// browser can send no UDP — the block never appears and the paste field
	// below stays the whole road, exactly as it was.
	const nearby_row = el("nearby")
	const boxes_box = el("boxes")
	const nearby_said = el("nearby-said")
	let asked_house = false

	const say_nearby = (text) => {
		if (!nearby_said) return
		nearby_said.textContent = text ?? ""
		nearby_said.hidden = !text
	}

	/** The host of a dialable address — `http://192.168.1.10:4000` → `192.168.1.10:4000` */
	const host_of = (address) => {
		try {
			return new URL(address).host
		} catch {
			return String(address ?? "")
		}
	}

	/**
	 * **One row, one button.** A native `<button>` and not a div with a key
	 * handler: the platform's own focus walk *is* the D-pad on a television
	 * (arrows move focus, Enter presses), so the room's arrow keys work here
	 * for the same reason they work on every other control in the app.
	 */
	const row_of = (box) => {
		const button = document.createElement("button")
		button.type = "button"
		button.className = "box"
		button.dataset.action = "pick-box"
		button.dataset.spec = JSON.stringify({ root: box.root, at: box.at })
		button.textContent = `${box.name} · ${host_of(box.at?.[0])}`
		return button
	}

	/** Ask once per visit to this step; a house is not polled. */
	const discover = () => {
		if (asked_house || !nearby_row) return
		const ask = bridge?.nearby
		// No seam, no list: a browser (or a shell older than this) keeps the
		// paste field, which is what a television with a keyboard uses anyway.
		if (!ask) return
		asked_house = true
		nearby_row.hidden = false
		say_nearby("Looking for a box in this house…")
		Promise.resolve(ask()).then(
			(boxes) => {
				const found = Array.isArray(boxes) ? boxes : []
				if (boxes_box) boxes_box.textContent = ""
				if (!found.length) {
					say_nearby(
						"No box of this house answered. On a browser tab nothing can " +
							"be found — paste the invite link below instead."
					)
					return
				}
				say_nearby("")
				for (const box of found) boxes_box?.appendChild(row_of(box))
			},
			(reason) => say_nearby(`The network wouldn't answer (${reason}) — paste the invite link below.`)
		)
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

		// Not signed in (or landed on /login): a **hand** is handed to the Svelte
		// login app, which has Register/Reset/admin-checkbox — the shell doesn't
		// duplicate it. The bridge captures the `Set-Cookie: auth=` from
		// `/auth/login`, so the core is logged in by the time the SPA
		// redirects back to the notes.
		//
		// **A screen is not handed a form** (`docs/vidni.md` §7.9): a television
		// has no keyboard, and the page a signed-out screen draws is the pairing
		// pose — six characters and a QR — which is the web shell's, at `HOME`
		// and nowhere else (`web/apps/talebox/Shell.svelte:475` draws `<Pair />`
		// when `/auth/user` says nobody; `app/src-tauri/src/protocol.rs:289`
		// is the one route there). The pose is already in hand: `shell_state`
		// answers it (`app/src-tauri/src/commands.rs:841`) and `@stores/pose`
		// obeys it. **This branch was dropping it** — every fresh install went to
		// `/login`, which is how a television met a login form instead of a code
		// (the owner, 2026-11-29).
		if (step === "login") {
			if (state?.pose === "screen") {
				// No placeholder to read: a screen's next frame is the code.
				location.href = HOME
				return
			}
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
		// The family step asks the house as well as the person: a television has
		// no keyboard, and a box that answers is one paste nobody has to type.
		if (step === "family") discover()
		// The Scan button is the platform's own scanner, so it is drawn only
		// where the core says one exists (`shell_state.scan`; Android). A
		// desktop gets no button rather than one that can't do anything.
		const scan_row = el("scan-row")
		if (scan_row) scan_row.hidden = !state?.scan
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
			if (last && last.startsWith(HOME)) {
				// **A room is where the member was, not where opening lands them.**
				// A notification's tap stores a chat's URL (`bridge.js`'s `remember`),
				// but `back means back` lands on the conversation list — and if the
				// WebView's own Back ever runs past tavla onto this page, honouring
				// the `?c=` would drop the member straight back into the very chat
				// they just left. So the path is honoured, its room is not.
				const at = new URL(last, location.href)
				at.searchParams.delete("c")
				path = at.pathname + at.search + at.hash
			}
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

	/**
	 * **One road, whatever carried the string.** A paste, a scan and a picked box
	 * are the same act: `family_set` reads the family out of one string, and the
	 * core's `Spec::parse` is the only thing that knows an invite's shape. A
	 * discovered box is just a blob nobody had to type — `{root, at}`, the same
	 * two fields the admin's invite carries.
	 */
	const set_family = (spec) => {
		show_error()
		const form = el("form-node")
		busy(form, true)
		invoke("family_set", { spec }).then(
			() => {
				busy(form, false)
				refresh()
			},
			(reason) => {
				busy(form, false)
				show_error(reason)
			}
		)
	}

	el("form-node").addEventListener("submit", (e) => {
		e.preventDefault()
		// One string: the root key, the invite blob, or the pair link. The core
		// parses it — shell.js never has to know an invite's shape, and a wrong
		// paste is refused in the core's own sentence.
		set_family(el("node").value)
	})

	document.addEventListener("click", (e) => {
		const action = e.target?.dataset?.action
		if (!action) return
		show_error()
		if (action === "open-notes") open_notes()
		// A picked box: the row carries the invite blob it stands for, and the
		// road from here is the paste's — one string into `family_set`.
		if (action === "pick-box") {
			const spec = e.target.dataset.spec
			if (spec) set_family(spec)
		}
		if (action === "scan") {
			// One string back from the platform's own scanner (the box's pair
			// code: the family key and its address). It is the same thing the
			// field takes, so it goes in the field — the human sees what the
			// camera saw before Continue. Nothing is dialled here and no family
			// is set; `family_set` still does all of that, on Continue.
			const node = el("node")
			const button = el("scan")
			if (button) button.disabled = true
			invoke("scan").then(
				(scanned) => {
					if (button) button.disabled = false
					if (!scanned) {
						status_box.textContent =
							"No code scanned — you can still paste or type it."
						return
					}
					node.value = scanned
					status_box.textContent = "Scanned — check it, then press Continue."
					node.focus?.()
				},
				(reason) => {
					if (button) button.disabled = false
					show_error(reason)
				}
			)
		}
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
			// Coming back here is a fresh visit: the house is asked again, and
			// the old list is dropped rather than shown as if it were new.
			asked_house = false
			if (boxes_box) boxes_box.textContent = ""
			if (nearby_row) nearby_row.hidden = true
			say_nearby("")
			render()
		}
	})

	/**
	 * The `talebox://pair?r=…&a=…` door. A shared link opens the app, and
	 * what it carries is the *same* pair link a paste carries — the core
	 * parses it (`Spec::parse`) and hands back a verdict: the family's
	 * spoken name, or its own refusal sentence. This screen only decides
	 * what to do with it, and never learns the link's shape.
	 *
	 * Not configured: the link is a Continue — applied at once, and the
	 * name it got is shown. Already in a family: never a silent switch;
	 * the name is shown and a person confirms, and the switch is the same
	 * `family_set` road the form takes.
	 */
	let handled_link = 0
	const link_note = el("link-note")
	const link_switch = el("link-switch")
	const link_keep = el("link-keep")
	const show_link = (text) => {
		if (!link_note) return
		link_note.textContent = text ?? ""
		link_note.hidden = !text
	}
	// `ask` is the confirm's action, or null to hide the buttons
	const offer_link = (ask) => {
		if (link_switch) {
			link_switch.hidden = !ask
			link_switch.onclick = ask ?? null
		}
		if (link_keep) {
			link_keep.hidden = !ask
			link_keep.onclick = ask
				? () => {
						offer_link(null)
						show_link("")
					}
				: null
		}
	}
	const apply_link = (url) =>
		invoke("family_set", { spec: url }).then(refresh, show_error)
	const handle_link = (verdict) => {
		// Emitted and cold-start-taken are one link, and the stamp says so
		if (!verdict || verdict.seq <= handled_link) return
		handled_link = verdict.seq
		if (verdict.reason) {
			offer_link(null)
			show_link("")
			show_error(verdict.reason)
			return
		}
		const name = verdict.name ?? verdict.root
		const mine = state?.family?.root
		// A fresh install: the link configures, exactly as a Continue would
		if (!mine) {
			show_link(`Family: ${name}`)
			offer_link(null)
			apply_link(verdict.url)
			return
		}
		if (mine === verdict.root) {
			show_link(`This link is already your family: ${name}`)
			offer_link(null)
			return
		}
		// Another family: name it and ask — a silent switch would lose the
		// journal's place without a word
		show_link(`This link names another family: ${name}. Switch?`)
		offer_link(() => {
			offer_link(null)
			show_link("")
			apply_link(verdict.url)
		})
	}
	if (bridge?.listen) {
		bridge.listen("talebox://pair", handle_link)
		// A cold start's link arrived before this page existed; the core
		// kept it, and this is the read that takes it
		invoke("deep_link_current").then(
			(verdict) => handle_link(verdict),
			() => {}
		)
	}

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
