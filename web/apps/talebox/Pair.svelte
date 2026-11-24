<script>
	/**
	 * **The pairing pose** (`docs/vidni.md` §7.9) — what a screen with no
	 * session draws instead of the gear.
	 *
	 * The owner's complaint it answers, verbatim: *"when I install the app on
	 * the google tv how exactly am I to log in … I'm gonna be hit with a paste
	 * the link which is almost impossible through a remote"*. So the screen has
	 * **no input at all**: it mints a code and a private handle, draws six
	 * characters big enough to read across a room and a QR a phone can open,
	 * and polls the box until a hand approves. Everything about the code that
	 * is not a pixel is `pair.js`; the key it is bound to is `keys.js`.
	 *
	 * **It survives a reload and a wall.** The pair is kept in `localStorage`
	 * (the pose's own habit) and re-minted when its 60 s is up, so a screen
	 * left on for an hour still shows a code a hand can type. A store that
	 * refuses re-mints on the next load, which is slower and still honest.
	 *
	 * **A collected session is a login.** The box answers `200` with the same
	 * `Set-Cookie` `/login` writes, so the page reloads into the ordinary
	 * screen pose — the gear — with the browser holding a real session. There
	 * is no second session shape for a paired screen.
	 *
	 * **Not the address step.** Discovery — *boxes in this house*, the UDP
	 * probe a fresh install finds its box with (`docs/vidni.md` §7.9.1) — is
	 * deliberately not here: a screen reaches this pose only when it is
	 * already in a family and has lost its session (*Forget this screen*), so
	 * it always has an address to mint against. A fresh install lands on the
	 * app's own first-run page (`app/src/shell.js`), and that is where the list
	 * of discovered boxes is drawn.
	 */
	import { onDestroy, onMount } from "svelte";
	import { get } from "svelte/store";
	import { qr_svg } from "@utils/qr";
	import { device$, held_device, keep_device } from "@stores/pose";
	import {
		device_name,
		drop_pair,
		held_pair,
		keep_pair,
		pair_url,
		still_valid,
	} from "./pair.js";
	import { screen_key } from "./keys.js";

	/** How often the screen asks whether a hand has approved, ms. The box's
	 *  poll limiter is one a second with a minute's burst (`serve.rs`), and a
	 *  screen asking every two seconds is nowhere near it. */
	const POLL_MS = 2000;
	/** After a refused or throttled mint, wait before asking again — a screen
	 *  that hammered a rate limiter would be one the box answers `429` to all
	 *  night. */
	const RETRY_MS = 6000;

	/** The code and the private handle we are drawing, or `null` while the
	 *  first mint is in flight. */
	let held = null;
	/** The QR, as an SVG string — `<path>`s of exactly `pair_url`. */
	let qr = "";
	/** One honest line when the box refused a mint; never a blank screen. */
	let said = "";
	/** The key this screen drew its code with; kept for a re-mint after 60 s. */
	let key = null;
	/** `Date.now()` of the next thing the tick is allowed to do. */
	let next = 0;
	let timer = 0;
	let gone = false;

	async function post(path, body, method = "POST") {
		const r = await fetch(path, {
			method,
			credentials: "same-origin",
			headers: body === null ? {} : { "content-type": "application/json" },
			body: body === null ? undefined : JSON.stringify(body),
		});
		const text = await r.text();
		let parsed = text;
		try {
			parsed = text ? JSON.parse(text) : null;
		} catch {
			// a refusal is a plain sentence, and it stays one
		}
		return { status: r.status, ok: r.ok, body: parsed };
	}

	const sentence = (answer) => {
		if (typeof answer.body === "string" && answer.body) return answer.body;
		if (answer.body && typeof answer.body.why === "string") return answer.body.why;
		return `The box answered ${answer.status}.`;
	};

	/** **Draw a new code.** The mint binds it to this screen's key; the handle
	 *  stays here and is never drawn. A refused mint is said and retried after
	 *  [`RETRY_MS`] — the ground stays black and the sentence on it. */
	async function mint() {
		said = "";
		try {
			key = key || (await screen_key());
			// The screen's stage row is addressed by its key's proquint
			// (`pair.js::device_name`), so the picker's row and the roster's
			// device are the same name — which is what *Forget this screen*
			// hands back to auth. Both the kept word and the store move: the
			// store is what this page addresses its stage row with.
			const name = device_name(key.public);
			if (name && held_device() !== name) keep_device(name);
			if (name && get(device$) !== name) device$.set(name);
			const answer = await post("/auth/pair", {
				device_pub: key.public,
				name: name || get(device$),
			});
			if (!answer.ok) {
				said = sentence(answer);
				next = Date.now() + RETRY_MS;
				return;
			}
			held = keep_pair({
				code: answer.body.code,
				handle: answer.body.handle,
				expires: answer.body.expires,
			});
			qr = qr_svg(pair_url(held.code));
			next = Date.now() + POLL_MS;
		} catch (e) {
			said = e?.message ?? "The box couldn't give this screen a code.";
			next = Date.now() + RETRY_MS;
		}
	}

	/** **One poll.** 202 is "not yet"; 200 is the session, and the box has
	 *  already written the cookie a login writes, so the page reloads into the
	 *  gear. A dead pair (expired, or swept by a restart) is dropped and a new
	 *  code minted — a wall screen must never sit on a code nobody can use. */
	async function poll() {
		try {
			const answer = await post(`/auth/pair/${held.code}/collect`, {
				handle: held.handle,
			});
			if (answer.status === 200) {
				gone = true;
				location.reload();
				return;
			}
			if (answer.status === 202) {
				next = Date.now() + POLL_MS;
				return;
			}
			if (answer.status === 403) {
				const why = sentence(answer);
				if (/expired|isn't on this box/i.test(why)) {
					drop_pair();
					held = null;
					qr = "";
					await mint();
					return;
				}
				said = why;
				next = Date.now() + RETRY_MS;
				return;
			}
			// 429 and anything else: try again on the next tick, quietly.
			next = Date.now() + Math.max(POLL_MS, RETRY_MS);
		} catch {
			next = Date.now() + RETRY_MS;
		}
	}

	async function tick() {
		if (gone || Date.now() < next) return;
		if (!still_valid(held)) {
			drop_pair();
			held = null;
			qr = "";
			await mint();
			return;
		}
		await poll();
	}

	onMount(() => {
		mint();
		timer = setInterval(tick, 1000);
		return () => clearInterval(timer);
	});

	onDestroy(() => {
		gone = true;
		clearInterval(timer);
	});
</script>

<!-- svelte-ignore a11y-no-static-element-interactions -->
<section class="pair" data-pair>
	{#if held}
		<p class="say">To use this screen, approve it from your phone.</p>
		<div class="code" data-pair-code aria-label={`Pairing code ${held.code}`}>
			{held.code}
		</div>
		<div class="square" data-pair-qr>{@html qr}</div>
		<p class="hint" data-pair-hint>
			Talebox on your phone → the <b>Auth</b> gear → <b>Federation</b> →
			<b>Pair a screen</b>, then type these six characters (or scan the square).
			That gear is the keeper's — ask them if it isn't you.
		</p>
	{:else}
		<p class="say">Asking the box for a code…</p>
	{/if}
	{#if said}<p class="said" data-pair-said>{said}</p>{/if}
</section>

<style>
	/* **A television read across a room.** The ground is the room's black, the
	   ink is the room's white, and the code is sized like the gear rather than
	   like a caption: `min(9rem, 16vw)` is ~300 px at 1600x1000 and ~62 px on
	   a 390 px phone — six characters at the size a person can read from a
	   sofa. The QR is the one the auth invites already draw (`@utils/qr`). */
	.pair {
		position: fixed;
		inset: 0;
		background: #000;
		color: #fff;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: clamp(0.9rem, 3.5vh, 2.4rem);
		padding: 4vmin;
		text-align: center;
		box-sizing: border-box;
		overflow: hidden;
	}

	.say {
		margin: 0;
		font-size: clamp(1rem, 2.4vmin, 1.6rem);
		font-weight: 500;
		letter-spacing: 0.02em;
		opacity: 0.92;
	}

	.code {
		font-size: min(9rem, 16vw);
		line-height: 1;
		font-weight: 600;
		letter-spacing: 0.08em;
		/* a code is read, not selected, and tabular figures keep the six
		   characters from jittering while the QR settles */
		font-variant-numeric: tabular-nums;
		user-select: none;
	}

	.square {
		width: min(34vh, 60vw);
		aspect-ratio: 1;
		background: #fff;
		border-radius: 0.6rem;
		padding: 0.6rem;
		box-sizing: border-box;
		display: grid;
		place-items: center;
	}

	.square :global(svg) {
		width: 100%;
		height: 100%;
		display: block;
	}

	.hint {
		margin: 0;
		max-width: 34em;
		font-size: clamp(0.9rem, 1.9vmin, 1.25rem);
		line-height: 1.45;
		opacity: 0.72;
	}

	.hint b {
		font-weight: 600;
		opacity: 1;
	}

	.said {
		margin: 0;
		max-width: 34em;
		font-size: clamp(0.85rem, 1.7vmin, 1.1rem);
		line-height: 1.4;
		opacity: 0.75;
	}
</style>
