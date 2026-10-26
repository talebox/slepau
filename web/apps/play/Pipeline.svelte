<script>
	/**
	 * Pipeline — the voice-room act: one conversation, the wire, and where the
	 * time went.
	 *
	 * The third page beside Speech and Music, and the only one that holds a
	 * **socket open**. `ws://…/v1/voice/session` (`pipeline.js`) is one socket
	 * for a whole conversation: `HELLO` is a binary frame written the moment it
	 * opens, the `AUDIO` frames a person is speaking travel as they are
	 * recorded, and the turn's events come back as the engine's own SSE text —
	 * one block per text message — read on the same socket. `HELLO` opens the
	 * session (the rate the client's own context runs at, the voice, the
	 * endpoint window); `TURN` opens a turn with the ordered transcript
	 * **before** the audio; `TEXT` is a typed turn that skips the ears
	 * entirely; `AUDIO`/`COMMIT`/`CANCEL`/`SPEAKING` are the rest of the
	 * uplink. Nothing is awaited turn-by-turn: `onmessage` runs for the life of
	 * the socket, and every event lands in the open turn.
	 *
	 * **The socket itself says when the session is gone.** There is no response
	 * status here. A handshake that is refused (a wrong path, an engine that is
	 * not there) fires `error` and then `close` with code 1006 and no reason,
	 * and the page names the socket it dialled rather than a status it never
	 * saw. A refusal the engine makes *after* the handshake — a HELLO that is
	 * not JSON, a rate outside its band, a first frame that is not HELLO —
	 * arrives as an `error` event on the socket, followed by a clean close
	 * (1000); that in-band error is the session's own refusal. Either way the
	 * bar stops saying "session live" the moment the socket is gone.
	 *
	 * **Three roads, all first-class.** A typed turn needs no microphone and no
	 * permission, so it is the deterministic one and sits first; the microphone
	 * is `getUserMedia` into an `AudioContext` whose own rate goes into
	 * `HELLO` (the box resamples — nothing here hand-rolls a resampler) and an
	 * `AudioWorklet` that posts s16le frames; a dropped clip is decoded by an
	 * `AudioContext` at the declared rate and paced into the same `AUDIO`
	 * frames as if it were live, which is what makes the page testable without
	 * a mic.
	 *
	 * **The showpiece is the waterfall.** `turn.done` carries the whole
	 * per-turn latency set; every closed turn keeps its own card, and a leg the
	 * turn did not use is drawn `—`, never `0` — a typed turn has no
	 * `t_audio_first_recv`, a `COMMIT`ed turn has no `t_end_of_turn_at`, and
	 * the difference between "instant" and "not on this road" is the fact.
	 *
	 * **One press of `● record` is a conversation, not a turn.** The mode is
	 * `endpoint`: the engine's own detector closes each turn after its
	 * `silence_ms` window of quiet, and with the microphone still up the page
	 * opens the next turn the instant `turn.done` lands — question, answer,
	 * question, without touching the button, and never a `COMMIT` inside the
	 * loop.
	 *
	 * **No barge-in.** The session is half-duplex (`ready.half_duplex`; measured
	 * 2026-10-17 on `tarak:4040`): it hears nothing between its own
	 * `transcript.final` and the next `TURN`, a `SPEAKING`(1) speech start
	 * produced no `interrupted` and a `CANCEL` cut nothing — the answer arrives
	 * whole. The page then tried cutting it on its own microphone's energy, and
	 * that gate false-positived on a room. It is gone: an answer plays to its
	 * end, the microphone decides nothing but the brake below, and talking over
	 * the engine is left to `✕ cancel` until the session can interrupt itself.
	 *
	 * The rules — the framing, the bodies, the vocabulary, the waterfall and
	 * its gaps, the lamps `ready.stub` lights, the URL's scheme swap and the
	 * close's own refusal — are `pipeline.js`, celled in `pipeline.test.js`;
	 * this file owns the DOM, the socket, the audio context and the wire's
	 * live state.
	 */
	import { onDestroy, onMount } from "svelte";
	import Player from "@comps/Player.svelte";
	import { mic_refusal, pcm_floats, roster_of, roster_url, sse_parse } from "./speech.js";
	import {
		audio_frame,
		cancel_frame,
		chunks_of,
		close_refusal,
		commit_frame,
		DEFAULT_INSTRUCTIONS,
		DEFAULT_MAX_TOKENS,
		DEFAULT_SILENCE_MS,
		DEFAULT_SYSTEM_MODE,
		DEFAULT_VOICE,
		frame_bytes_of,
		frame_seconds_of,
		hello_frame,
		mono_of,
		ms_line,
		pcm_s16,
		peak_of,
		ready_facts_of,
		segments_of,
		silence_frames,
		speaking_frame,
		stage_lamps,
		text_frame,
		turn_frame,
		turns_to_history,
		voice_frame,
		waterfall_of,
		ws_url,
	} from "./pipeline.js";
	import PipelineAdvanced from "./PipelineAdvanced.svelte";
	import Refusal from "./Refusal.svelte";

	/** The stage base, the same one the room's other pages dial. */
	export let base = "";
	/** The session, said up to the room's header (`Audio.svelte` binds it), so
	 *  the bar says whether this page is live. */
	export let note = "";

	// the knobs — every HELLO-fixed one is re-read when the session opens
	let voice = DEFAULT_VOICE;
	let silence_ms = String(DEFAULT_SILENCE_MS);
	let max_tokens = String(DEFAULT_MAX_TOKENS);
	let system_mode = DEFAULT_SYSTEM_MODE;
	let instructions = DEFAULT_INSTRUCTIONS;
	let rate = "24000";
	let frame_ms = "80";
	let close = "endpoint";
	let announce = true;

	// the roster, for the voice picker's list (the field takes any id)
	let roster = [];
	let roster_note = "";

	// the session — one socket, held open
	let wire = null; // the WebSocket, while its handshake holds
	let buffer = ""; // SSE text still in flight, one block per message
	let session = null; // {declared, sent, ready, facts, lamps}
	let connecting = false;
	let session_note = "";

	/** The socket is there *and* open: the one test every send makes. */
	const wire_open = () => !!wire && wire.readyState === WebSocket.OPEN;

	// the turns: `open` is the live one, `turns` the closed ones, kept to compare
	let turns = [];
	let open = null;
	let turn_seq = 0;
	let error = null;
	let say = "";

	// playback: one player for the whole page, at the TTS stage's own rate
	let player = null;
	let player_rate = 24000;
	let player_live = false;

	// the microphone
	let mic = { stream: null, ctx: null, src: null, node: null, sink: null, on: false, error: null };
	let tap_url = "";

	// the paced road (a dropped clip, and the trailing silence a detector needs)
	let pacer = null;
	let paced = 0;
	let clip = null; // {name, pcm, seconds, rate}

	// the listen loop — one press, turns that keep coming — see `heard`
	const VOICE_FLOOR = 1200; // a frame's loudest sample (of 32768) that is a voice
	const HOLD_MS = 500; // the beat a turn that heard nothing leaves before the next
	let hold = 0; // when a `no_speech` turn closed — the loop's one brake

	$: knob_rate = Number(rate) || 24000;
	$: frame_bytes = frame_bytes_of(knob_rate, frame_ms);
	// The identifiers the knobs are read by are spelled here, not hidden in a
	// helper: Svelte's reactive statement only re-runs on what it can see.
	$: stale =
		!!session &&
		session.sent &&
		(Number(rate) !== session.sent.rate ||
			voice !== session.sent.voice ||
			system_mode !== session.sent.system_mode ||
			Number(silence_ms) !== session.sent.silence_ms ||
			instructions.trim() !== session.sent.voice_instructions);
	$: if (session) note = `${session.facts ? `${session.facts.voice} · ${session.declared} Hz · ` : ""}session live`;

	/** The HELLO-fixed fields as they were when the session opened, so the page
	 *  can say when a knob's change needs a fresh `HELLO` (`stale`, above). */
	function sent_now(want_rate) {
		return {
			rate: Number(want_rate),
			voice,
			system_mode,
			silence_ms: Number(silence_ms),
			voice_instructions: instructions.trim(),
		};
	}

	onMount(async () => {
		await ask_roster();
		await connect(knob_rate);
	});

	async function ask_roster() {
		roster_note = "";
		try {
			const res = await fetch(roster_url(base));
			if (!res.ok) {
				roster_note = `the roster answered ${res.status}`;
				return;
			}
			const got = roster_of(await res.json());
			roster = got.rows.map((r) => r.id);
		} catch (e) {
			roster_note = e?.message ?? "could not reach the box";
		}
	}

	/** Open the session: a socket on the session's own URL, `HELLO` the first
	 *  thing written once it opens, then one text message per event read for
	 *  the life of the socket. The rate is the argument's — the microphone's
	 *  own context rate when it is the source — so the declared rate is always
	 *  the bytes' real one. Resolves `true` once `HELLO` is away, `false` when
	 *  the socket never opened. */
	function connect(want) {
		close_session();
		error = null;
		session_note = "";
		const want_rate = Number(want) || knob_rate;
		const sent = sent_now(want_rate);
		connecting = true;
		return new Promise((resolve) => {
			let sock;
			try {
				sock = new WebSocket(ws_url(base));
			} catch (e) {
				connecting = false;
				error = close_refusal(1006, "", ws_url(base));
				session_note = `${ws_url(base)} — the socket would not open (${e?.message ?? e})`;
				resolve(false);
				return;
			}
			wire = sock;
			// binary uplink (the framed HELLO/AUDIO/…), text downlink (SSE)
			sock.binaryType = "arraybuffer";
			let settled = false;
			const settle = (v) => {
				if (settled) return;
				settled = true;
				resolve(v);
			};
			sock.onopen = () => {
				if (wire !== sock) return settle(false);
				session = { declared: sent.rate, sent, ready: null, facts: null, lamps: [] };
				buffer = "";
				settle(
					send(
						hello_frame({
							rate: sent.rate,
							voice: sent.voice,
							voice_instructions: sent.voice_instructions,
							system_mode: sent.system_mode,
							silence_ms: sent.silence_ms,
							t_client: Date.now(),
						}),
					),
				);
			};
			/** One websocket message is one SSE block; the buffer keeps the
			 *  parser honest even if a block ever arrives split. */
			sock.onmessage = (ev) => {
				if (wire !== sock) return;
				buffer += typeof ev.data === "string" ? ev.data : "";
				const parsed = sse_parse(buffer);
				buffer = parsed.rest;
				for (const e of parsed.events) take(voice_frame(e));
			};
			// Never opened (a refused handshake, no engine): name it now, so the
			// bar cannot keep saying "session live" while `close` is on its way.
			sock.onerror = () => {
				if (wire !== sock) return;
				connecting = false;
				error = close_refusal(1006, "", ws_url(base));
				session_note = error.message;
				settle(false);
			};
			sock.onclose = (ev) => {
				if (wire !== sock) return;
				settle(false);
				on_closed(ev);
			};
		});
	}

	/** The socket went away under the page: the engine closed it (an idle
	 *  timeout, a restart, its own refusal read above), or it dropped. The bar
	 *  must stop saying "session live" and the note must say which it was. A
	 *  turn that was still open is closed as abandoned. */
	function on_closed(ev) {
		wire = null;
		buffer = "";
		connecting = false;
		const said = close_refusal(ev?.code, ev?.reason, ws_url(base));
		if (!session_note) session_note = said.message;
		if (!error && ev?.code !== 1000 && ev?.code !== 1005) error = said;
		if (open) abandon("the session closed");
		session = null;
		note = "";
	}

	function close_session() {
		const sock = wire;
		wire = null; // detach first: a deliberate close says nothing
		buffer = "";
		try {
			sock?.close();
		} catch {}
		session = null;
		connecting = false;
		if (open) abandon("a new session was opened");
		note = "";
	}

	/** A turn that never got its `turn.done` — the session went away under it.
	 *  It stays in the list, marked, rather than vanishing. */
	function abandon(why) {
		if (!open) return;
		open.state = "abandoned";
		open.why = why;
		open.wf = waterfall_of(null);
		turns = [...turns, open].slice(-12);
		open = null;
		stop_pacer();
		hold = 0;
		mic_stop();
		player?.release();
	}

	function send(bytes) {
		if (!wire_open()) return false;
		try {
			wire.send(bytes);
			return true;
		} catch (e) {
			error = { status: 0, code: "session_closed", message: `the session is not taking frames — ${e?.message ?? e}` };
			return false;
		}
	}

	/** One downlink event into the state it belongs to. */
	function take(frame) {
		const type = frame?.type;
		if (type === "ready") {
			const facts = ready_facts_of(frame);
			session = { ...(session ?? { declared: 0, sent: null }), ready: frame, facts, lamps: stage_lamps(frame) };
			player_rate = facts.tts_rate || 24000;
			connecting = false;
			return;
		}
		if (type === "error") {
			error = frame.error ?? { status: 0, code: "in_band", message: frame.text || "the session refused" };
			return;
		}
		if (!open) return;
		switch (type) {
			case "turn.started":
				open.started = frame;
				break;
			case "transcript.partial":
				open.partial = String(frame.text ?? "");
				open.partial_seq = frame.seq;
				break;
			case "transcript.end_of_turn":
				open.end_of_turn = frame;
				break;
			case "transcript.final":
				open.final = String(frame.text ?? "");
				open.partial = "";
				open.final_frame = frame;
				break;
			case "response.text.delta":
				open.answer += String(frame.delta ?? "");
				break;
			case "speech.clause":
				open.clauses = [...open.clauses, frame];
				break;
			case "audio.delta":
				open.audio_bytes += frame.pcm.byteLength;
				open.frames += 1;
				// an engine that does barge in still cuts the answer here; the frames
				// after the cut are dropped rather than played into the next turn
				if (!open.interrupted) player?.push(pcm_floats(frame.pcm));
				if (announce && !open.speaking) {
					open.speaking = true;
					send(speaking_frame(true));
				}
				break;
			case "speech.done":
				open.speech = frame;
				break;
			case "response.done":
				open.response = frame;
				break;
			case "interrupted":
				open.interrupted = frame;
				player?.release();
				break;
			case "turn.done":
				close_turn(frame);
				break;
		}
	}

	function open_turn(kind, said, source_name = "") {
		const id = ++turn_seq;
		// the ordered transcript *before* the audio, the wire's own order
		const history = turns_to_history(turns);
		open = {
			id,
			kind,
			source_name,
			said: said ?? "",
			partial: "",
			final: "",
			answer: "",
			clauses: [],
			audio_bytes: 0,
			frames: 0,
			speaking: false,
			committed: false,
			cancelled: false,
			interrupted: null,
			response: null,
			speech: null,
			end_of_turn: null,
			final_frame: null,
			started: null,
			done: null,
			wf: null,
			state: "open",
			from: Date.now(),
		};
		return { id, history };
	}

	function close_turn(done) {
		player?.end();
		if (announce && open.speaking) send(speaking_frame(false));
		open.done = done;
		open.wf = waterfall_of(done);
		// the ears' final is what the person said on the microphone road
		if (!open.said) open.said = open.final;
		open.state = done.t_interrupted != null || open.interrupted ? "interrupted" : open.cancelled ? "cancelled" : "done";
		open.spoken_bytes = open.response?.spoken_bytes ?? open.audio_bytes;
		const closed = open;
		turns = [...turns, open].slice(-12);
		open = null;
		stop_pacer();
		// the microphone survives a turn end while recording: the next turn opens
		// on the spot, with the transcript so far. That is the listen loop.
		if (!mic.on) {
			mic_stop();
			return;
		}
		next_turn(closed);
	}

	/**
	 * The loop's next turn — no second press, and no `mic_stop()`. One brake: a
	 * turn that heard nothing (`response.done.reason === "no_speech"`) is not
	 * reopened on the instant, because a silent room or a fake capture device
	 * would otherwise close and open turns back to back forever; `hold` waits
	 * for the person's voice again, plus a beat.
	 */
	function next_turn(closed = null) {
		if (!mic.on || open || !wire_open()) return;
		if (closed?.response?.reason === "no_speech") {
			hold = Date.now();
			return;
		}
		const { id, history } = open_turn("mic", "");
		if (!send(turn_frame({ turn_id: id, history, max_tokens: Number(max_tokens) || DEFAULT_MAX_TOKENS, t_client: Date.now() }))) {
			open = null;
			return;
		}
	}

	/**
	 * What the microphone is saying, one frame at a time. It decides exactly one
	 * thing now — the brake: a held `no_speech` turn opens again on the first
	 * frame that is a voice, never before, so a silent room cannot spin the loop.
	 * The barge-in gate that used to live here is gone (see the file's header).
	 */
	function heard(frame) {
		if (hold && Date.now() - hold >= HOLD_MS && peak_of(frame) >= VOICE_FLOOR) {
			hold = 0;
			next_turn();
		}
	}

	// — the typed road: no microphone, no permission, deterministic —

	async function send_text() {
		const text = say.trim();
		if (!text || open) return;
		error = null;
		if (!wire_open() && !(await connect(knob_rate))) return;
		const { id, history } = open_turn("text", text);
		if (!send(text_frame({ turn_id: id, text, history }))) {
			open = null;
			return;
		}
		say = "";
	}

	// — the microphone road: its own context rate, declared in HELLO —

	const Tap = `
class VoiceTap extends AudioWorkletProcessor {
	constructor(options) {
		super();
		const want = (options.processorOptions && options.processorOptions.frame) || 1280;
		this.frame = Math.max(128, Math.round(want / 128) * 128);
		this.buf = new Int16Array(this.frame);
		this.at = 0;
	}
	process(inputs) {
		const ch = inputs[0] && inputs[0][0];
		if (!ch) return true;
		for (let i = 0; i < ch.length; i++) {
			const v = ch[i] < -1 ? -1 : ch[i] > 1 ? 1 : ch[i];
			this.buf[this.at++] = v < 0 ? v * 0x8000 : v * 0x7fff;
			if (this.at === this.frame) {
				this.port.postMessage(this.buf.buffer, [this.buf.buffer]);
				this.buf = new Int16Array(this.frame);
				this.at = 0;
			}
		}
		return true;
	}
}
registerProcessor("voice-tap", VoiceTap);
`;

	const Ctx = () => window.AudioContext || window.webkitAudioContext;

	/** One `AudioContext` at the rate asked for. The constructor is held in a
	 *  local first because `new (Ctx())({...})` is rewritten by the parcel
	 *  minifier to `new Ctx()({...})` — a different expression, which throws
	 *  `not a constructor` in the built page (the dev lane's unminified bundle
	 *  does not show it; the pixels lane does). */
	const new_ctx = (opts) => {
		const Ctor = Ctx();
		return new Ctor(opts);
	};

	function tap_module() {
		if (!tap_url) tap_url = URL.createObjectURL(new Blob([Tap], { type: "application/javascript" }));
		return tap_url;
	}

	async function mic_start() {
		mic.error = null;
		if (!window.isSecureContext || !navigator.mediaDevices?.getUserMedia) {
			mic.error = mic_refusal({
				name: "SecurityError",
				message: "not a secure context — the microphone needs https, or localhost",
			});
			return false;
		}
		try {
			mic.stream = await navigator.mediaDevices.getUserMedia({ audio: true });
		} catch (e) {
			mic.error = mic_refusal(e);
			return false;
		}
		try {
			mic.ctx = new_ctx({ sampleRate: knob_rate });
			await mic.ctx.resume?.();
			await mic.ctx.audioWorklet.addModule(tap_module());
			mic.src = mic.ctx.createMediaStreamSource(mic.stream);
			mic.node = new AudioWorkletNode(mic.ctx, "voice-tap", {
				processorOptions: { frame: frame_bytes_of(mic.ctx.sampleRate, frame_ms) / 2 },
			});
			// the sink is silent and only there so the graph pulls the tap;
			// nothing is monitored, so nothing feeds back
			mic.sink = mic.ctx.createGain();
			mic.sink.gain.value = 0;
			mic.node.connect(mic.sink);
			mic.sink.connect(mic.ctx.destination);
			mic.src.connect(mic.node);
			mic.node.port.onmessage = (e) => {
				if (!mic.on || !wire_open()) return;
				const frame = new Uint8Array(e.data);
				heard(frame);
				send(audio_frame(frame));
			};
			mic.on = false;
			return true;
		} catch (e) {
			mic.error = { status: 0, code: "worklet", message: `the audio worklet would not start — ${e?.message ?? e}` };
			mic_stop();
			return false;
		}
	}

	function mic_stop() {
		mic.on = false;
		try {
			mic.node?.port?.close?.();
			mic.node?.disconnect();
			mic.src?.disconnect();
			mic.sink?.disconnect();
		} catch {}
		try {
			mic.ctx?.close();
		} catch {}
		mic.stream?.getTracks().forEach((t) => t.stop());
		mic.node = null;
		mic.src = null;
		mic.sink = null;
		mic.ctx = null;
		mic.stream = null;
	}

	/** **Record**, not hold: one press opens the turn and turns the mic on, the
	 *  next press stops it — and between them the loop runs itself: the engine's
	 *  detector closes each turn, and `close_turn` opens the next one while the
	 *  mic is up. A conversation is turn after turn, and a hold per turn is a
	 *  hand that cannot take notes. The mic's own rate is what `HELLO` declares,
	 *  so the context comes up first and the session follows it. A press that
	 *  lands while the mic is still opening cancels it (`talk_want`) rather than
	 *  being lost. */
	let talk_want = false;

	async function talk_down() {
		if (open || connecting) return;
		error = null;
		stop_pacer();
		hold = 0;
		talk_want = true;
		if (!mic.ctx && !(await mic_start())) return;
		if (!(await ensure_session(mic.ctx?.sampleRate))) return;
		const { id, history } = open_turn("mic", "");
		if (!send(turn_frame({ turn_id: id, history, max_tokens: Number(max_tokens) || DEFAULT_MAX_TOKENS, t_client: Date.now() }))) {
			open = null;
			mic_stop();
			return;
		}
		mic.on = talk_want;
		if (!talk_want) {
			if (close === "commit") commit_now();
			else flush_silence();
		}
	}

	/** The button's one gesture: off → record, on → stop, and a press while the
	 *  mic is still opening cancels the open instead of queueing a second turn. */
	function toggle_talk() {
		if (mic.on) return talk_up();
		if (talk_want) {
			talk_want = false;
			return;
		}
		talk_down();
	}

	/** Stop: end the loop. The uplink's live frames stop here, then the turn in
	 *  progress is closed the way the knob says — a little silence for the
	 *  detector (`endpoint`, the loop's own mode) or `COMMIT` now — and
	 *  `close_turn` puts the microphone down because `mic.on` is already false. */
	function talk_up() {
		talk_want = false;
		if (!mic.on) return;
		mic.on = false;
		hold = 0;
		if (!open) {
			mic_stop();
			return;
		}
		if (close === "commit") commit_now();
		else flush_silence();
	}

	// — the clip road: decoded at the declared rate, paced as if live —

	async function pick_clip(event) {
		const file = event?.target?.files?.[0] ?? event?.dataTransfer?.files?.[0];
		if (event?.target) event.target.value = "";
		if (!file || open) return;
		error = null;
		try {
			const raw = await file.arrayBuffer();
			const ctx = new_ctx({ sampleRate: knob_rate });
			const decoded = await ctx.decodeAudioData(raw);
			const mono = mono_of(Array.from({ length: decoded.numberOfChannels }, (_, i) => decoded.getChannelData(i)));
			const at = ctx.sampleRate;
			await ctx.close?.();
			clip = { name: file.name, pcm: pcm_s16(mono), seconds: mono.length / at, rate: at };
		} catch (e) {
			error = {
				status: 0,
				code: "clip",
				message: `${file.name} — the browser would not decode it (${e?.message ?? e})`,
			};
			return;
		}
		await play_clip();
	}

	async function play_clip() {
		if (!clip || open) return;
		error = null;
		if (!(await ensure_session(clip.rate))) return;
		const { id, history } = open_turn("clip", "", clip.name);
		if (
			!send(turn_frame({ turn_id: id, history, max_tokens: Number(max_tokens) || DEFAULT_MAX_TOKENS, t_client: Date.now() }))
		) {
			open = null;
			return;
		}
		const chunks = chunks_of(clip.pcm, frame_bytes_of(session.declared, frame_ms));
		// a detector needs quiet *in the stream* before it will close the turn
		if (close === "endpoint") chunks.push(...silence_frames(Number(silence_ms) + 400, session.declared, frame_ms));
		pace(chunks, () => {
			if (close === "commit") commit_now();
		});
	}

	function on_drop(event) {
		event.preventDefault();
		pick_clip(event);
	}

	/** One frame per its own duration, so a clip lands at the pace a person
	 *  would have spoken it. */
	function pace(chunks, on_done) {
		stop_pacer();
		const step = Math.max(5, Math.round(frame_seconds_of(session.declared, frame_ms) * 1000));
		let i = 0;
		paced = 0;
		pacer = setInterval(() => {
			if (!open || !wire_open()) {
				stop_pacer();
				return;
			}
			if (i >= chunks.length) {
				stop_pacer();
				on_done?.();
				return;
			}
			send(audio_frame(chunks[i++]));
			paced = i;
		}, step);
	}

	function stop_pacer() {
		if (pacer) clearInterval(pacer);
		pacer = null;
	}

	/** Trailing quiet after a release, so the detector can close the turn. */
	function flush_silence() {
		pace(silence_frames(Number(silence_ms) + 400, session.declared, frame_ms), () => {});
	}

	// — closing a turn by hand —

	function commit_now() {
		if (!open || open.committed) return;
		open.committed = true;
		send(commit_frame());
	}

	/** Stop the turn — one flag, all three stages — and let the engine answer
	 *  `interrupted` and a `turn.done` that still closes it. This is the page's
	 *  own cancel; it is also the only way to talk over an answer the session
	 *  will not interrupt (see the file's header). */
	function cancel_now() {
		if (!open) return;
		open.cancelled = true;
		send(cancel_frame());
		stop_pacer();
		mic.on = false;
		player?.release();
	}

	/** The session must declare the rate it is actually sent, so a source with
	 *  a different rate gets a fresh `HELLO` — never a mid-turn one. */
	async function ensure_session(want) {
		const want_rate = Number(want) || knob_rate;
		if (session && session.declared === want_rate && wire_open()) return true;
		if (open) return true;
		return connect(want_rate);
	}

	async function reopen() {
		if (open || connecting) return;
		mic_stop();
		await connect(session?.declared ?? knob_rate);
	}

	function on_player_error(refusal) {
		error = refusal;
	}

	const leg = (turn, key) => turn?.wf?.legs?.find((l) => l.key === key)?.ms ?? null;

	onDestroy(() => {
		stop_pacer();
		mic_stop();
		player?.release();
		close_session();
		if (tap_url) URL.revokeObjectURL(tap_url);
	});
</script>

<main class="pipeline" data-play="pipeline">
	<section class="say">
		<!-- The session, said the way the bar says the roster: what is live. -->
		<div class="session" data-play="session">
			<span class="state" class:live={!!session} data-play="session-state">
				{session ? "session live" : connecting ? "connecting…" : "no session"}
			</span>
			{#if session?.facts}
				<span class="quiet facts" data-play="session-facts">
					{session.declared} Hz declared · box {session.facts.sample_rate} Hz ·
					silence {session.facts.silence_ms} ms · frame {session.facts.frame_ms} ms ·
					tts {session.facts.tts_rate} Hz / {session.facts.tts_frame_ms} ms ·
					{session.facts.half_duplex ? "half-duplex" : "full-duplex"}
				</span>
				<span class="lamps" data-play="lamps">
					{#each session.lamps as lamp}
						<span
							class="lamp"
							class:stub={lamp.stub === true}
							class:real={lamp.stub === false}
							data-lamp={lamp.key}
							title={lamp.note}>{lamp.label} {lamp.stub === null ? "?" : lamp.stub ? "stub" : "real"}</span
						>
					{/each}
				</span>
			{/if}
			<span class="grow"></span>
			{#if session_note}<span class="quiet bad-note" data-play="session-note">{session_note}</span>{/if}
			{#if stale}<span class="quiet" data-play="stale">a knob changed — connect again to send it in HELLO</span>{/if}
			<button class="tiny" data-play="connect" on:click={reopen} title={session ? "open a fresh session" : "open a session"}
				>{session ? "↻" : "connect"}</button
			>
		</div>

		<div class="act" data-play="act">
			<input
				class="ask"
				bind:value={say}
				data-play="say"
				spellcheck="false"
				placeholder="type a turn — no microphone, no permission"
				on:keydown={(e) => (e.key === "Enter" && send_text())}
			/>
			<button data-play="send" on:click={send_text} disabled={!!open || !say.trim()}>TEXT</button>
			<button
				class="talk"
				class:on={mic.on}
				data-play="talk"
				on:pointerdown={(e) => {
					e.preventDefault();
					// A press, not a hold: this very row re-lays-out the moment the
					// turn opens (commit/cancel appear, the `ask` input gives up its
					// `flex-grow`), so a gesture that waits for `pointerup` is a
					// gesture the slide can swallow. `pointerdown` is always on the
					// button, and the toggle does not care where the finger goes
					// after that.
					toggle_talk();
				}}
				on:keydown={(e) => {
					if (e.key !== "Enter" && e.key !== " ") return;
					e.preventDefault();
					toggle_talk();
				}}
				title={mic.on ? "stop recording — end the loop and close the turn the knob names" : "record — turns keep coming until you press stop"}
				>{mic.on ? "■ stop" : "● record"}</button
			>
			<label class="clip" data-play="clip" title="a clip paced into AUDIO frames as if it were live">
				▤ {clip ? `${clip.name} · ${clip.seconds.toFixed(1)} s` : "drop a clip"}
				<input type="file" accept="audio/*,.wav,.webm,.mp3,.flac,.m4a,.ogg" on:change={pick_clip} />
			</label>
			{#if open}
				<button data-play="commit" on:click={commit_now} disabled={open.committed}
					>⏎ {open.committed ? "committed" : "commit"}</button
				>
				<button class="bad-btn" data-play="cancel" on:click={cancel_now}>✕ cancel</button>
			{/if}
		</div>

		{#if mic.error}<Refusal error={mic.error} label="mic" />{/if}
		{#if error}<Refusal error={error} label="session" />{/if}

		{#if open}
			<section class="turn live" data-play="open-turn" data-turn={open.id}>
				<header>
					<span class="who"
						>turn {open.id} · {open.kind}{open.source_name ? ` · ${open.source_name}` : ""}</span
					>
					<span class="quiet state">
						{open.cancelled ? "cancelling…" : open.committed ? "committed" : "open"}
						{#if open.partial_seq}· ears seq {open.partial_seq}{/if}
						{#if open.end_of_turn}· end of turn at {open.end_of_turn.at_ms} ms{/if}
						{#if open.final_frame}· {open.final_frame.reason}{/if}
					</span>
				</header>
				{#if open.said}
					<p class="said" data-play="said">{open.said}</p>
				{:else if open.partial}
					<p class="said" data-play="partial">{open.partial}<span class="caret"></span></p>
				{:else if open.kind !== "text"}
					<p class="said quiet" data-play="said">the ears have nothing yet…</p>
				{/if}
				{#if open.final}
					<p class="said final" data-play="final">{open.final}</p>
				{/if}
				<p class="answer" data-play="answer">
					{#each segments_of(open.answer, open.clauses) as seg}
						{#if seg.clause}<mark
								class="clause"
								title="clause {seg.clause.clause_id} · covers {seg.clause.covers?.[0]}–{seg.clause.covers?.[1]}"
								data-clause={seg.clause.clause_id}>{seg.text}</mark
							>{:else}{seg.text}{/if}
					{/each}
					{#if open.answer && !open.response}<span class="caret"></span>{/if}
				</p>
				{#if open.clauses.length}
					<ul class="clauses" data-play="clauses">
						{#each open.clauses as c}
							<li>
								<code>#{c.clause_id}</code> covers {c.covers?.[0]}–{c.covers?.[1]} · “{c.spoken}”
							</li>
						{/each}
					</ul>
				{/if}
				{#if open.interrupted}
					<p class="bad" data-play="interrupted">
						interrupted — {open.interrupted.cause} at {ms_line(open.interrupted.at_ms)} ·
						{open.interrupted.spoken_bytes} bytes were heard of
						{open.interrupted.generated_bytes}
					</p>
				{/if}
				{#if open.speaking}
					<p class="quiet tiny" data-play="speaking-sent">SPEAKING(1) sent — the speaker is not silent</p>
				{/if}
				{#if pacer}
					<p class="quiet tiny" data-play="pacing">pacing — {paced} frames sent{clip ? ` of ${Math.ceil(clip.pcm.byteLength / frame_bytes)}` : ""}</p>
				{/if}
			</section>
		{/if}

		<!-- One player for the page, mounted whether or not audio has landed, so
		     the first frame's `push` has an instance: the TTS stage's own rate,
		     which is not the rate HELLO declared. -->
		<Player
			bind:this={player}
			src=""
			name=""
			label="the answer"
			rate={player_rate}
			on_error={on_player_error}
			bind:live={player_live}
		/>

		<!-- The showpiece: every closed turn's own waterfall, kept to compare. -->
		<section class="waterfall" data-play="waterfall">
			<h2>where the time went</h2>
			{#if !turns.length}
				<p class="quiet">
					A closed turn lands here: the whole latency waterfall, in the order the
					stages ran, with the steps between them. A leg a turn did not use is
					“—”, not “0” — a typed turn has no audio coming up, and a
					<code>COMMIT</code>ed one never runs the endpoint detector.
				</p>
			{/if}
			{#if turns.length > 1}
				<div class="compare" data-play="compare">
					{#each turns as t}
						<span class="chiplet" data-compare={t.id}>
							<b>#{t.id}</b> {t.kind} · ttft {ms_line(leg(t, "t_ttft"))} · first audio
							{ms_line(leg(t, "t_first_audio_delta"))} · done {ms_line(leg(t, "t_response_done"))}
						</span>
					{/each}
				</div>
			{/if}
			{#each [...turns].reverse() as t (t.id)}
				<article class="card" data-play="turn-card" data-turn={t.id}>
					<header>
						<b>turn {t.id}</b> · {t.kind}{t.source_name ? ` · ${t.source_name}` : ""} ·
						{t.state}{#if t.done} · {ms_line(t.done.t)} since t0{/if}
					</header>
					{#if t.said}<p class="said quiet">said “{t.said}”</p>{/if}
					{#if t.answer}<p class="answer" data-play="answer">{t.answer}</p>{/if}
					{#if t.wf}
						<ol class="legs" data-play="legs">
							{#each t.wf.legs as l}
								<li class:unused={l.ms === null} data-leg={l.key}>
									<span class="what">{l.what}</span>
									<span class="ms">{ms_line(l.ms)}</span>
									{#if l.gap}
										<span class="gap" class:unused={l.gap.ms === null} data-gap={l.gap.label}
											>{l.gap.ms === null ? "—" : `+${ms_line(l.gap.ms)}`} <em>{l.gap.label}</em></span
										>
									{/if}
								</li>
							{/each}
						</ol>
						<p class="tail" data-play="tail">
							{#each t.wf.tail as row}
								<span>{row.label} <b>{ms_line(row.ms)}</b></span>
							{/each}
							<span>generated <b>{t.wf.gen_tokens}</b> tokens</span>
							{#if t.wf.cache}
								<span
									>cache <b>{t.wf.cache.hit_tokens}/{t.wf.cache.prompt_tokens}</b> hit · lookup
									{t.wf.cache.lookup_ms.toFixed(2)} ms</span
								>
							{/if}
							{#if t.wf.prefill}
								<span>prefill <b>{t.wf.prefill.tokens}</b> tokens / {ms_line(t.wf.prefill.ms)}</span>
							{/if}
						</p>
					{/if}
					{#if t.interrupted}
						<p class="bad">
							interrupted — {t.interrupted.cause}, {t.interrupted.spoken_bytes} bytes heard
						</p>
					{/if}
					{#if t.why}<p class="quiet">{t.why}</p>{/if}
				</article>
			{/each}
		</section>
	</section>

	<section class="side">
		<PipelineAdvanced
			bind:voice
			bind:silence_ms
			bind:max_tokens
			bind:system_mode
			bind:instructions
			bind:rate
			bind:frame_ms
			bind:close
			bind:announce
			{roster}
			{roster_note}
			facts={session?.facts ?? null}
		/>
	</section>
</main>

<style>
	.pipeline {
		flex: 1 1 auto;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 24em);
		gap: var(--pad, 0.7em);
		padding: var(--pad, 0.7em);
	}
	.say,
	.side {
		min-height: 0;
		min-width: 0;
	}
	.say {
		display: flex;
		flex-direction: column;
		gap: var(--gap, 0.6em);
		overflow-y: auto;
	}
	.say > :global(*) {
		flex: 0 0 auto;
	}
	.side {
		overflow-y: auto;
	}
	.session {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4em 0.6em;
		border: 1px solid var(--line, var(--border));
		border-radius: 8px;
		padding: 0.35em 0.55em;
		font-size: var(--t-sm, 0.85em);
	}
	.state {
		font-weight: 600;
		opacity: 0.6;
	}
	.state.live {
		opacity: 1;
		color: var(--tone-ok, #2a8);
	}
	.facts {
		font-variant-numeric: tabular-nums;
	}
	.lamps {
		display: inline-flex;
		gap: 0.3em;
	}
	.lamp {
		border: 1px solid var(--line, var(--border));
		border-radius: 999px;
		padding: 0 0.5em;
		font-size: var(--t-xs, 0.75em);
		opacity: 0.85;
	}
	.lamp.real {
		border-color: var(--tone-ok, #2a8);
	}
	.lamp.stub {
		border-color: var(--tone-bad, #b00);
		color: var(--tone-bad, #b00);
	}
	.grow {
		flex: 1 1 auto;
	}
	.bad-note {
		color: var(--tone-bad, #b00);
	}
	.act {
		display: flex;
		align-items: center;
		gap: 0.5em;
		flex-wrap: wrap;
	}
	.act .ask {
		flex: 1 1 12em;
		min-width: 8em;
		font: inherit;
	}
	.act .talk.on {
		font-weight: 600;
	}
	.clip {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		border: 1px dashed var(--line, var(--border));
		border-radius: 6px;
		padding: 0.25em 0.6em;
		font-size: var(--t-sm, 0.85em);
		cursor: pointer;
	}
	.clip input {
		display: none;
	}
	.bad-btn {
		color: var(--tone-bad, #b00);
	}
	.turn {
		border: 1px solid var(--line, var(--border));
		border-radius: 8px;
		padding: 0.5em 0.6em;
		display: flex;
		flex-direction: column;
		gap: 0.3em;
	}
	.turn header {
		display: flex;
		justify-content: space-between;
		gap: 0.6em;
		flex-wrap: wrap;
		font-size: var(--t-sm, 0.85em);
	}
	.turn .who {
		font-weight: 600;
	}
	.said {
		margin: 0;
	}
	.said.final {
		font-weight: 600;
	}
	.answer {
		margin: 0;
		white-space: pre-wrap;
	}
	mark.clause {
		background: color-mix(in srgb, var(--links, #2b6) 16%, transparent);
		border-radius: 3px;
	}
	.caret {
		display: inline-block;
		width: 0.5em;
		height: 1em;
		margin-left: 0.15em;
		vertical-align: text-bottom;
		background: currentColor;
		opacity: 0.6;
		animation: blink 1s steps(2, start) infinite;
	}
	@keyframes blink {
		to {
			visibility: hidden;
		}
	}
	.clauses {
		margin: 0;
		padding-left: 1.1em;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.85;
	}
	.waterfall h2 {
		font-size: var(--t-md, 0.95em);
		margin: 0 0 0.3em;
	}
	.compare {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3em;
		margin-bottom: 0.4em;
	}
	.chiplet {
		border: 1px solid var(--line, var(--border));
		border-radius: 999px;
		padding: 0.1em 0.55em;
		font-size: var(--t-xs, 0.75em);
		font-variant-numeric: tabular-nums;
	}
	.card {
		border: 1px solid var(--line, var(--border));
		border-radius: 8px;
		padding: 0.45em 0.6em;
		margin-bottom: 0.45em;
	}
	.card header {
		font-size: var(--t-sm, 0.85em);
	}
	.card .said,
	.card .answer {
		margin: 0.2em 0;
	}
	.legs {
		list-style: none;
		margin: 0.3em 0 0;
		padding: 0;
		font-size: var(--t-sm, 0.85em);
	}
	.legs li {
		display: flex;
		align-items: baseline;
		gap: 0.5em;
		flex-wrap: wrap;
		border-top: 1px dotted var(--line, var(--border));
		padding: 0.1em 0;
	}
	.legs li:first-child {
		border-top: 0;
	}
	.legs .what {
		flex: 1 1 12em;
		opacity: 0.75;
	}
	.legs .ms {
		font-variant-numeric: tabular-nums;
		font-weight: 600;
		min-width: 4.5em;
		text-align: right;
	}
	.legs .gap {
		flex: 0 0 auto;
		font-variant-numeric: tabular-nums;
		color: var(--links, #2b6);
	}
	.legs .gap em {
		font-style: normal;
		opacity: 0.6;
	}
	.unused {
		opacity: 0.45;
	}
	.tail {
		display: flex;
		flex-wrap: wrap;
		gap: 0.15em 0.9em;
		margin: 0.35em 0 0;
		font-size: var(--t-xs, 0.75em);
		opacity: 0.85;
	}
	.tiny {
		font-size: var(--t-xs, 0.75em);
	}
	.quiet {
		opacity: 0.7;
	}
	.bad {
		margin: 0;
		color: var(--tone-bad, #b00);
	}
	button {
		margin: 0;
	}
	@media (max-width: 44em) {
		.pipeline {
			display: block;
			overflow-y: auto;
			padding: 0.5em;
		}
		.say,
		.side {
			overflow: visible;
		}
		.side {
			margin-top: 0.8em;
		}
	}
</style>
