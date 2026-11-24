<script context="module">
	import { writable } from "svelte/store";
	// **Which origin an element's body is asked on** (`@utils/origin`): the core's
	// loopback origin serves the same node paths with real HTTP semantics, and the
	// webview's own door does not — it buffers a whole body and caps a range at 4
	// MiB, so an `<audio>` never learns its length and a picture is a document.
	// Every write *to an element* (a `src`, a `srcset`, the off-document `Image`
	// the walk warms into the cache) goes through these; everything above them
	// keeps its door paths, because the tile's keys, its `srcset` rungs and its
	// upgrade list are the *record's* identity, not the wire's.
	//
	// Here in the module block, not the instance one: `key_of` below is module
	// scope and `media_path` is what takes a mapped `currentSrc` back to the
	// path the door serves.
	import { media_path, media_srcset, media_url } from "@utils/origin";
	// The browser reuses a same-document image by URL without consulting
	// HTTP semantics — `no-store` included — so once stand-in pixels have
	// painted under the canonical URL, that URL means the stand-in for the
	// whole page session, whatever the network says. The antidote has the
	// same lifetime: a page-session list of URL → object URL of the real
	// bytes, consulted by every stage paint. Module-level on purpose —
	// walks recreate the component; the pin (and so the list) outlives it.
	const upgraded$ = writable(new Map());
	// Keys are path+query: `currentSrc` reports absolute URLs, our src
	// attributes are relative.
	const key_of = (url) => {
		// A mapped URL (`@utils/origin`) is a node path with the loopback origin
		// in front of it — the key is the *path* the door serves, so the origin
		// comes off first (`media_path`), exactly as the page's own does when the
		// browser absolutizes a relative src. The probes below (`retry_after`,
		// `upgrade_eta`) then ask the door, which is the machine that can answer
		// "building, come back" rather than a second spelling of the same bytes.
		const raw = media_path(url);
		try {
			const u = new URL(raw, location.origin);
			return u.pathname + u.search;
		} catch {
			return raw;
		}
	};
	// The element's pick is whichever candidate loaded (`currentSrc`), so
	// an upgrade matches if *any* candidate has one.
	const upgrade_of = (map, src, srcset) =>
		map.get(key_of(src)) ??
		(srcset
			? srcset
					.split(",")
					.map((c) => map.get(key_of(c.trim().split(/\s+/)[0])))
					.find(Boolean)
			: undefined);
	function record_upgrade(url, blob) {
		upgraded$.update((map) => {
			const key = key_of(url);
			const old = map.get(key);
			if (old) URL.revokeObjectURL(old);
			map.set(key, URL.createObjectURL(blob));
			return map;
		});
	}
</script>

<script>
	import { createEventDispatcher, onDestroy } from "svelte";
	import { get } from "svelte/store";
	import { retry_after, upgrade_eta } from "@utils/network";
	import {
		dims_of,
		duration_pretty,
		kind_of,
		landed,
		poster_q,
		poster_at,
		probe_of,
		srcset_for,
		VIDEO_STAGE_Q,
	} from "@utils/media";
	import { bytes_to_pretty } from "@utils/utils";
	import { record_id } from "@utils/record";
	import { FAMILIES, OUTLINE, family_of, label_of } from "./file_icons";
	import { as_of, auto_retry, tile_wait, waits_for_bytes } from "./lens";
	import { make_query, query_from_uri } from "./store";
	// A video's and a sound's bytes are the shell's one element
	// (`@stores/sound`), so re-asking them after a refusal is a store call —
	// `reload` is the one spelling of it (`reask` below). Read with `get` and
	// not `$sound`: a grid mounts one of these per cell, and a subscription per
	// cell would wake every tile on a playing sound's every tick.
	import { reload as sound_reload, sound } from "@stores/sound";
	// Two players, two names: `./Player.svelte` is the *video* chrome (drawn in
	// the house's ink, `Scrub.svelte` its timeline); `@comps/Player.svelte` is
	// the family's audio player, which the audio tile below adopts.
	import Player from "./Player.svelte";
	import AudioPlayer from "@comps/Player.svelte";

	export let {
		media,
		query = "",
		/** `sizes` for the `srcset` the probe lets us build honestly */
		sizes = undefined,
		/** Owner-side scrub previews (building a sprite needs an account) */
		scrub = false,
		/** Grid mode: render the pre-warmed thumb but overlay kind scent
		 * (duration/play/filename), and a text tile for binaries. Details
		 * passes no `grid` and gets the real player, untouched. */
		grid = false,
		/** **Which face a sound wears here.** `"strip"` — play, the wave, the
		 * clock — is a chat's, a note's and a tile's; `"ring"` is the viewer's
		 * dial (`Details.svelte`, the only stage). A picture and a document
		 * never read it: they are not sounds. */
		face = "strip",
		...rest
	} = $$props;

	// The stage renders a snapshot (m/mq/g), never the live props: a walk
	// only lands here after its first paint is warm (see `gate` below), so
	// the old frame — whatever kind it was — holds until the swap.
	// check_upgrade's move, extended to every arrival. Seeded from the props:
	let m = media;
	let mq = query;
	let g = grid;

	// A request *for* an image is an image, whatever the source is: that's how
	// video posters, pdf pages and audio waveforms all land in the same grid.
	// A binary has nothing to show either way — grid mode always gets the
	// text tile, whether the request wanted an image (a cell's thumb) or the
	// file itself (the stage): both would only be a broken element.
	//
	// The decision itself is `lens.js`'s `as_of` — pure, and pinned there,
	// because a *shelf* hands this component its props and has to be able to
	// hold what those props mean (K4 of `docs/ui/plan.md` §Owed). This
	// file only parses the query string out of the wire's shape.
	const tile_of = (media, query, grid) => as_of(media, query_from_uri(query) ?? {}, grid);
	$: q = query_from_uri(mq) ?? {};
	$: wants_image = q.type?.startsWith("image") ?? false;
	$: kind = kind_of(m);
	$: as = tile_of(m, mq, g);
	// A binary has no pre-warmed thumb; the grid shows a text tile instead of
	// a broken <img>. The chip is a short word for the file's kind (zip, docx,
	// …) — extension first, cleaned mime second, "file" if neither reads.
	$: kind_label = label_of(m?.meta?.type, m?.name);
	$: size_label = bytes_to_pretty(m?.meta?.size);
	// The tile's family icon: one hue and one mark per family (see file_icons),
	// so a shelf of binaries reads at a glance. Light chroma, hue does the work.
	$: family = FAMILIES[family_of(m?.meta?.type, m?.name)];
	$: family_tint = family.hue != null ? `color: oklch(0.68 0.14 ${family.hue})` : "";
	$: pages = probe_of(m)?.pages;
	// Past 1:2 vertical this is almost never a photo — it's a scroll capture,
	// and its middle is a random slab. The top is the part that means something.
	$: dims = dims_of(m);
	$: crop_top = g && !!dims && dims[0] / dims[1] < 0.5;
	// A tiny source blown up to tile size is mush, and its smallness is itself
	// a property worth seeing: it sits at its own size on a card instead.
	$: tiny = g && !!dims && dims[0] < 300 && dims[1] < 300;
	// Page count made physical: the cover sits on a stack of sheets peeking
	// out diagonally, one step per layer and log₂(pages) deep — a 142-page
	// manual should *look* thick. One box-shadow, alternating paper-edge and
	// shadow lines, plus a soft drop underneath for the depth.
	$: edge =
		g && kind === "document" && pages > 1
			? Math.min(10, Math.round(2 + Math.log2(pages)))
			: 0;
	$: stack_style = edge
		? `width: calc(100% - ${edge}px); height: calc(100% - ${edge}px); box-shadow: ${Array.from(
				{ length: edge },
				(_, i) => `${i + 1}px ${i + 1}px 0 ${i % 2 ? "#8888" : "#dddd"}`,
			).join(", ")}, ${edge}px ${edge}px 5px #0007;`
		: "";

	const url_of = (id, query) => `/kurji/kurji/${id}${make_query(query)}`;
	// The image default's key (`default_version["image"]`), spelled out: it's
	// what a bare `/kurji/kurji/{id}` resolves to for a raster, and naming it
	// here is what lets the no-query stage carry an honest srcset. Also the
	// document stage's first page, shown without ever loading the PDF viewer
	// — which renders every page and is jank each time ←/→ lands on one.
	const stage_q = { type: "image/webp", max: "4000_2" };
	const doc_src_of = (id) => `/kurji/kurji/${id}?type=image/webp&max=2000_2`;
	// **The stage's top rung is the zoom's, not the fit's.** `Details.svelte`
	// makes `sizes` follow the zoom, so a magnified box is free to climb to
	// 4000; at fit on a 1× screen the browser still takes the 1000 (the 2000
	// on a dense one) and the 4000 candidate is never fetched. The document
	// still's `src` stays at 2000 — it is the fallback for an element with no
	// `srcset`, and the ladder above it is what a box wanting more picks from.
	// The poster keys are the box's own pre-warmed ones, and `utils/media.js`'s
	// `poster_q` is the one place the kind→key rule is spelled: the gallery's
	// plain `500_2` for an audio waveform or a pdf page, and a video's own
	// `ss=1` rung — never a plain frame 0, and never a key nothing builds.
	// The *stage*'s video poster is a rung up (`VIDEO_STAGE_Q`): the player's
	// own still, with room for a player.
	const video_poster_of = (id) => poster_at(id, VIDEO_STAGE_Q);
	const poster_of = (media) => poster_at(media?.id, poster_q(media));

	$: src = url_of(m?.id, mq);
	// A bare stage URL serves the image default — the same rungs an explicit
	// `max=2000_2` ask offers, so the browser may take a smaller one when the
	// box it's painting into doesn't need 2000². Only for an empty query: an
	// explicit query is the user's exact ask and stays untouched.
	$: srcset = wants_image
		? srcset_for(m?.id, m, q)
		: !mq && kind === "raster"
			? srcset_for(m?.id, m, stage_q)
			: undefined;
	$: doc_src = doc_src_of(m?.id);
	$: doc_srcset = srcset_for(m?.id, m, stage_q);
	// The upgrade list wins over any candidate the element would pick —
	// the canonical URLs are pinned to stand-in pixels for the session
	$: up = upgrade_of($upgraded$, src, srcset);
	$: doc_up = upgrade_of($upgraded$, doc_src, doc_srcset);
	$: duration = probe_of(m)?.duration;
	// A length is worth showing where the element can't: on a poster, not next to
	// a player's own controls
	$: badge = as === "image" && duration_pretty(duration);
	// Same idea for a document: the page count is the poster's one honest hint
	$: pages_badge = g && kind === "document" && pages > 1 && `${pages} pages`;

	$: video_poster = video_poster_of(m?.id);
	$: poster = poster_of(m);
	// **What the file says about itself** — a track's own title, artist and
	// album off the record's probe (ID3/Vorbis comments; a picture's probe has
	// none of the three). The OS's card is the one place they are said
	// (`NowPlaying.kt`'s `describe`), and a filename is a poor substitute for
	// an album: `""` here is the file being silent, never a guess.
	$: tags = {
		title: probe_of(m)?.title || "",
		artist: probe_of(m)?.artist || "",
		album: probe_of(m)?.album || "",
	};

	const dispatch = createEventDispatcher();
	// **Is this kind up?** — the latch `wait` reads, and it means what it says
	// for every kind: a picture is up when its raster has landed (`lens.js`'s
	// `waits_for_bytes`), and the kinds that fetch nothing of their own — a
	// player, a document's still, **a sound** — are up the moment they are
	// drawn. It used to be `as !== "image"`, which called every sound and video
	// "loaded" before a byte arrived — and that lie is what made an audio's
	// refusal render nowhere (the placeholder is the only road the words have).
	// A refusal clears it (`on_error`) whatever the kind.
	let loaded = !waits_for_bytes(tile_of(media, query, grid));
	/**
	 * The picture element's own latch for the tiles whose content is *not*
	 * the tile's picture: a document's still (the reader button is the tile's
	 * state, and no placeholder may cover it). Set by the element's `load`,
	 * cleared by its `error` — and by the tile's turn (`commit`, `reask`) — so
	 * a failed ask hides its element instead of wearing the browser's
	 * torn-image mark and the file's name.
	 */
	let shown = false;
	let error;
	let building = false;
	let attempt = 0;
	let retry_n = 0;
	let timer;
	/** A document shows its first page until you ask for the reader */
	let doc_opened = false;
	// A skeleton is calm; a spinner is a claim that this is taking a while.
	// Only make the claim once it's true — a cached thumb landing in a frame
	// or two never earns one.
	let slow = false;
	let slow_timer;
	const SLOW_MS = 400;

	// What this tile says while its content isn't up yet — the rule is
	// `lens.js`'s `tile_wait` (pure, pinned there): a build in progress says
	// `deriving…` and never a retry, a real refusal says the retry (for every
	// kind — a sound's and a video's included), and a wait still short of the
	// clock says nothing at all. In `grid` the placeholder is transparent — the
	// cell's own ground and the member's own mark show through, so a slow tile
	// is the member's tile plus a quiet word, never a hole.
	$: wait = tile_wait({ loaded, building, slow, error });

	// A walk lands here first: warm the incoming media's first paint — the
	// image itself, a document's page, a video/audio poster — and only then
	// swap the snapshot the stage renders. The old frame stays up the whole
	// time, so every kind-to-kind step is a swap on ready bytes, not a flash.
	// Capped: past WARM_MS the swap lands anyway and the placeholder takes
	// over, so a dead network can't pin a stale frame.
	let warm_stamp = 0;
	// The held frame is silent while the next warms; past SLOW_MS that
	// silence reads as "my keypress did nothing". A small corner ring over
	// the old frame says the walk is happening, without covering anything.
	let warming = false;
	let warming_timer;
	const WARM_MS = 4000;
	const too_long = () => new Promise((_, no) => setTimeout(no, WARM_MS));
	$: gate(media, query, grid);
	function gate(next, next_q, next_g) {
		const stamp = ++warm_stamp;
		const commit = (warmed) => {
			if (stamp !== warm_stamp) return;
			clearTimeout(warming_timer);
			warming = false;
			const changed = `${next?.id}|${next_q}` !== `${m?.id}|${mq}`;
			m = next;
			mq = next_q;
			g = next_g;
			// The landing, announced: the lightbox turns its facts in step
			dispatch("land", { id: next?.id });
			// Same id/query (list refreshes hand us fresh objects) keeps all
			// its state — resetting `loaded` then would show a spinner that
			// never clears (no new load event fires).
			if (!changed) return;
			error = undefined;
			building = false;
			shown = false;
			attempt = 0;
			clearTimeout(timer);
			clearTimeout(upgrade_timer);
			upgrades = 0;
			standin_url = undefined;
			// A warm landing paints on ready bytes — no placeholder over the
			// swap. A cold one keeps its placeholder for the kinds that fetch
			// bytes of their own (a picture); a player, a document's still and a
			// sound's drawn face are their own elements' business (`shown`).
			loaded = warmed || !waits_for_bytes(tile_of(next, next_q, next_g));
			doc_opened = false;
		};
		// Same media, or nothing on stage worth holding — land it now. Still
		// a microtask out: gate runs inside Svelte's update pass, where the
		// derived src/as have already run — the compiler can't see that gate
		// assigns m/mq/g, so a synchronous commit would change them *after*
		// their derivations and nothing would re-run (the stuck-src bug).
		if (!next || !m || `${next.id}|${next_q}` === `${m.id}|${mq}` || !loaded) {
			Promise.resolve().then(() => commit(false));
			return;
		}
		clearTimeout(warming_timer);
		warming_timer = setTimeout(() => (warming = true), SLOW_MS);
		Promise.race([warm(next, next_q, next_g), too_long()]).then(
			() => commit(true),
			() => commit(false),
		);
	}
	/**
	 * The first paint, decoded into the image cache — a fetch alone would
	 * still leave a decode gap at the swap. Rejects on a 202/404, so a build
	 * in progress lands cold and falls through to the "Building…" path.
	 */
	function warm(next, next_q, next_g) {
		const a = tile_of(next, next_q, next_g);
		// A binary has no picture and a sound has nothing *to* warm: its face is
		// drawn from the peaks door's numbers (asked by the player itself) and its
		// body is `preload="none"`, so there is no first paint to have ready.
		if (a === "binary" || a === "audio") return Promise.resolve();
		// **The warm is an element too** — an off-document `<Image>`, which fetches
		// and decodes like the one the stage will paint. So it asks through the
		// same origin the stage's own attributes do (`media_url`, `media_srcset`):
		// warming one spelling and painting another is two bodies over the wire,
		// which is the one thing this pre-paint exists to avoid.
		const im = new Image();
		if (a === "image") {
			const qn = query_from_uri(next_q) ?? {};
			// Mirrors the stage's own srcset exactly — warming a different
			// URL than the element will pick would fetch twice. An upgraded
			// URL warms the upgrade instead, like the stage will paint it.
			const ss = qn.type?.startsWith("image")
				? srcset_for(next.id, next, qn)
				: !next_q && kind_of(next) === "raster"
					? srcset_for(next.id, next, stage_q)
					: undefined;
			const u = upgrade_of($upgraded$, url_of(next.id, next_q), ss);
			if (u) {
				im.src = u;
			} else {
				if (ss) {
					im.srcset = media_srcset(ss);
					if (sizes) im.sizes = sizes;
				}
				im.src = media_url(url_of(next.id, next_q));
			}
		} else if (a === "document") {
			const ss = srcset_for(next.id, next, stage_q);
			const u = upgrade_of($upgraded$, doc_src_of(next.id), ss);
			if (u) {
				im.src = u;
			} else {
				if (ss) {
					im.srcset = media_srcset(ss);
					im.sizes = sizes ?? "100vw";
				}
				im.src = media_url(doc_src_of(next.id));
			}
		} else {
			// A video paints its poster first; the element itself is
			// preload="none" either way.
			im.src = media_url(video_poster_of(next.id));
		}
		// decode() rejects for some content that renders fine (SVG on WebKit,
		// say) — trust the load events before calling the landing cold. A
		// *broken* image is `complete` too: `landed` is the tell, so a failed
		// ask stays cold rather than painting the browser's torn mark.
		return im.decode().catch(
			() =>
				new Promise((yes, no) => {
					if (im.complete)
						return landed(im.complete, im.naturalWidth) ? yes() : no();
					im.onload = yes;
					im.onerror = no;
				}),
		);
	}

	/** The template's remount key — video/audio/document recreate on it */
	$: key = `${m?.id}|${mq}`;

	$: watch_slow(loaded, building, error);
	function watch_slow(loaded) {
		clearTimeout(slow_timer);
		if (loaded) {
			slow = false;
			return;
		}
		slow_timer = setTimeout(() => (slow = true), SLOW_MS);
	}

	function on_load(e) {
		loaded = true;
		shown = true;
		building = false;
		// Grid thumbs are the pre-warmed rungs themselves — a HEAD per cell
		// would be a hundred pointless round trips. The stage is one element.
		// A blob: src is the upgrade itself landing — nothing left to ask.
		const url = e?.target?.currentSrc || e?.target?.src;
		if (!g && url && !url.startsWith("blob:")) check_upgrade(key_of(url));
	}
	/**
	 * A cached image is `complete` the moment the element exists, and its
	 * `load` still only fires a frame later — long enough to flash a
	 * placeholder over every cell a facet switch creates. Ask instead.
	 *
	 * Re-asked on every update, not just mount: the element persists across
	 * walks, and a landing whose src comes out *unchanged* (walking back
	 * mid-load, a transform that normalizes away) fires no load event ever
	 * — without this check the placeholder would sit there for good. The
	 * microtask lands after attributes settle, still before paint.
	 */
	function settled(node) {
		const check = () =>
			queueMicrotask(() => {
				if (!loaded && node.complete && node.naturalWidth)
					on_load({ target: node });
			});
		check();
		return { update: check };
	}
	/**
	 * The bytes on screen may be a stand-in — a smaller rung the service
	 * handed out while the real one builds (`x-upgrade-eta`). Wait out the
	 * build, fetch the real bytes, and record them in the page-session
	 * upgrade list (see the module block): the stage then swaps its src to
	 * the object URL in place, old frame up the whole time — a swap, not a
	 * flash. Recreating the element on the canonical URL is *not* an
	 * option: the document would repaint the pinned stand-in without ever
	 * touching the network. Capped so a build that keeps failing can't
	 * turn into a polling loop.
	 */
	let upgrades = 0;
	let upgrade_timer;
	// Set while the bytes on stage are a smaller rung: the URL to upgrade,
	// and the versions snapshot it was detected against.
	let standin_url;
	let standin_mark;
	async function check_upgrade(url) {
		if (upgrades >= 3) return;
		const wait = await upgrade_eta(url);
		if (!wait) {
			standin_url = undefined;
			return;
		}
		standin_url = url;
		standin_mark = JSON.stringify(m?.versions ?? null);
		clearTimeout(upgrade_timer);
		upgrade_timer = setTimeout(() => try_upgrade(url), wait * 1000);
	}
	/** Fetch the real rung and put it on the upgrade list — every stage
	 * paint of this URL, this one and future walks alike, takes it from
	 * there. (`cache: "reload"` also fixes the HTTP cache for the next
	 * page load.) */
	async function try_upgrade(url) {
		upgrades++;
		let blob;
		try {
			const r = await fetch(url, { cache: "reload" });
			if (!r.ok) return;
			// Still a stand-in? Look again — listing it now would paint
			// the same rung for nothing.
			if (r.headers.has("x-upgrade-eta")) return check_upgrade(url);
			blob = await r.blob();
		} catch {
			return;
		}
		standin_url = undefined;
		record_upgrade(url, blob);
	}
	// The eta is a guess; the socket knows. A finished build broadcasts
	// `media/<id>`, the subscription hands the stage a fresh record, and its
	// versions map changing is the tell — act right then instead of waiting
	// out a mis-predicted timer that gives up after a few tries. Covers both
	// pending shapes: a stand-in rung on stage, and the "Building…" wait.
	$: push_upgrade(m);
	function push_upgrade(mm) {
		if (!standin_url && !building) return;
		const mark = JSON.stringify(mm?.versions ?? null);
		if (mark === standin_mark) return;
		standin_mark = mark;
		if (standin_url) {
			clearTimeout(upgrade_timer);
			try_upgrade(standin_url);
		} else {
			clearTimeout(timer);
			reask();
		}
	}
	/**
	 * An element only ever says "error". Ask the server why: a build it predicts
	 * will be slow answers `202` + `Retry-After` rather than holding the
	 * connection, and that's a "not yet", not a failure.
	 *
	 * The question is the ask the element *really* made — a srcset candidate,
	 * a document's own first page — never the tile's base URL: the door can
	 * answer `200` for the base while the rung the browser picked is still
	 * queued. And a raster that failed is no longer up (`loaded` is its
	 * latch, and a kind that fetches bytes of its own loses it here too, so
	 * its placeholder may say the wait and then the refusal); a document's
	 * still puts its own element down (`shown`), and a refused body —
	 * a sound's or a video's — is a refused tile like any other, said by the
	 * placeholder over its player.
	 */
	async function on_error(event) {
		// **Two refusal vocabularies, one road.** An `<img>`/`<source>` hands an
		// Event whose target made the ask; the family player hands its own
		// refusal (`{status, code, message}`, `@comps/Player.svelte`) with no
		// target, so the tile's own `src` is the ask to take to the door. A
		// `play()` the browser refused is no fetch to retry — the bytes are
		// already here — so that code stops at the seam (`@stores/sound` now
		// reports a decode or HTTP failure as its own `media` code, never as an
		// autoplay refusal, so this does not swallow a body that would not load).
		if (event?.code === "autoplay") return;
		// **The ask is the door's own spelling of it** (`key_of`): `currentSrc` is
		// absolute, and on the app it carries the loopback origin — while the door
		// that can answer "building, come back" is the one at the path behind it.
		const asked = key_of(event?.target?.currentSrc || event?.target?.src || src);
		if (waits_for_bytes(as)) loaded = false;
		const wait = auto_retry(attempt) ? await retry_after(asked) : undefined;
		if (!wait) {
			building = false;
			error = true;
			return;
		}
		building = true;
		error = undefined;
		// The snapshot the push compares against — a versions change while
		// building means the build (or its error) just landed
		standin_mark = JSON.stringify(m?.versions ?? null);
		clearTimeout(timer);
		timer = setTimeout(() => reask(), wait * 1000);
	}
	/**
	 * Ask this record's bytes again, from the top — and **two roads lead here,
	 * only one of which is capped** (`lens.js`'s `auto_retry`).
	 *
	 * `by_hand` is a person pressing "Couldn't load — retry". A person's ask is
	 * not the automatic retry budget: a record that refused twenty times while
	 * its build was broken must still open the moment the build lands.
	 *
	 * The automatic road is the timer `on_error` sets from the door's own
	 * `Retry-After` and `push_upgrade`'s socket word. It spends the budget,
	 * because a build that keeps failing must not become a polling loop — and
	 * when the budget is gone it says the refusal rather than leaving
	 * `Building…` standing over a record nothing will ask again (a dead end is
	 * the bug, so the words stay and the hand's retry still works).
	 */
	function reask(by_hand = false) {
		if (by_hand) attempt = 0;
		else if (!auto_retry(attempt)) {
			building = false;
			error = true;
			return;
		} else attempt++;
		error = undefined;
		building = false;
		shown = false;
		// Which kinds are "up" again is `lens.js`'s rule: a raster has to land
		// again; a player's picture, a sound's drawn face and a document's
		// still are their own elements' business.
		loaded = !waits_for_bytes(as);
		doc_opened = false;
		// **The body is re-asked, not just the chrome.** A video's and a sound's
		// bytes live in the shell's one element, which still holds the src that
		// just failed: remounting the chrome re-points nothing, and `play()` on an
		// errored element rejects. `@stores/sound`'s `reload` is the one spelling
		// of "ask this body again" — and only this tile's own body, because the
		// shell may well be holding another record's sound.
		//
		// **Only this tile's own *record***, which is not the same test as its own
		// string: the strip that started these bytes may be spelled by a note's
		// href, and this `src` is the URI's own query (`url_of`) — one record, two
		// URLs (`@stores/sound`'s `id`). The string is the test only for a body
		// nothing can name.
		if (as === "audio" || as === "video") {
			const held = get(sound);
			const rid = m?.id || record_id(src);
			if (rid ? held.id === rid : held.src === src) sound_reload();
		}
		// Recreates the element so the browser refetches
		retry_n++;
	}
	/** The placeholder's own word: a person's ask. */
	function retry() {
		reask(true);
	}
	onDestroy(() => {
		clearTimeout(timer);
		clearTimeout(slow_timer);
		clearTimeout(upgrade_timer);
		clearTimeout(warming_timer);
	});
</script>

{#if as === "video"}
	<!-- Keyed on the snapshot's key: a media element ignores changes to its
	     <source> children after load, so a new id/query must *recreate* the
	     player — and the snapshot only advances once the new poster is warm
	     (see `gate`), so the old frame holds until the swap.

	     **The player is ours** (`Player.svelte`): the element is the engine, the
	     chrome — play, the timeline, the clock, mute, volume, full screen — is
	     drawn in the house's ink. The browser's own bar is not ours to style,
	     and next to the strip it read as a second tracker for the same video. -->
	{#key `${key}#${retry_n}`}
		<Player media={m} {src} poster={video_poster} title={m?.name ?? ""} {scrub} {on_error} />
	{/key}
{:else if as === "audio"}
	{#key `${key}#${retry_n}`}
		<!-- **A sound's face is drawn, not fetched.** It used to be a PNG of the
		     wave (`convert.rs::waveform`): one full decode per width, one colour,
		     nothing to scrub. The numbers behind it are one artifact per record
		     now (`@stores/peaks`) and the family player draws them in the tile's
		     own ink — `face` picks which pose (the viewer's dial, or the strip).

		     **The poster is still asked for — once, and only when it plays.**
		     `navigator.mediaSession` is the OS's own control surface and it takes
		     an image URL and nothing else, so the artwork survives on a sound
		     that has no picture to show: it is the *only* image an audio still
		     asks for, and a press on play is what makes a browser fetch it. Nothing
		     here paints it.

		     `preload="none"` because this tile's body may be a large file nobody
		     has asked for yet — the peaks payload carries the length, so the strip
		     can say how long the sound is before a byte of it is fetched. -->
		<div class="audio">
			<AudioPlayer
				src={src}
				id={m?.id}
				pose={face}
				artwork={poster}
				title={tags.title || m?.name || ""}
				artist={tags.artist}
				album={tags.album}
				name={m?.name ?? ""}
				label={m?.name ?? ""}
				preload="none"
				on_error={on_error}
			/>
		</div>
	{/key}
{:else if as === "document"}
	{#key `${key}#${retry_n}`}
		{#if doc_opened}
			<!-- The native reader, on demand only: it renders every page, so it's
			     not something to spring on each ←/→ landing. -->
			<object data={media_url(src)} type={m?.meta?.type} title={m?.name ?? ""}>
				<!-- The reader couldn't open: back to the still, whose own
				     machinery says why — the fallback image must never be the
				     browser's torn glyph and the file's name. -->
				<img
					alt={m?.name ?? ""}
					src={media_url(poster)}
					loading="lazy"
					on:error={() => (doc_opened = false)}
				/>
			</object>
		{:else}
			<!-- First page as a still, from the pre-warmed thumb up the image
			     ladder. Cheap to show, and the button below is the only thing
			     that ever wakes the reader. -->
			<button
				class="doc-open"
				title="Open document"
				on:click|stopPropagation={() => (doc_opened = true)}
			>
				<img
					on:error={(event) => {
						shown = false;
						on_error(event);
					}}
					on:load={on_load}
					class="fade"
					class:shown
					alt={m?.name ?? ""}
					src={doc_up ?? media_url(doc_src)}
					srcset={doc_up ? undefined : media_srcset(doc_srcset)}
					sizes={doc_up ? undefined : (sizes ?? "100vw")}
					loading="lazy"
				/>
				<span class="doc-pill">Open document</span>
			</button>
		{/if}
	{/key}
{:else if as === "binary"}
	<div class="binary">
		<svg
			class="file-icon"
			style={family_tint}
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.5"
			stroke-linecap="round"
			stroke-linejoin="round"
		>
			{#each OUTLINE as d}
				<path {d} />
			{/each}
			{#each family.glyph as d}
				<path {d} />
			{/each}
		</svg>
		<span class="name">{m?.name || "untitled"}</span>
		<span class="meta-line">
			<span class="chip">{kind_label}</span>
			{#if size_label}<span class="size">{size_label}</span>{/if}
		</span>
	</div>
{:else}
	<!-- Keyed on `retry_n` alone: a live <img> keeps its old pixels through
	     an src/srcset swap, so walking ids never flashes the placeholder.
	     The retry and upgrade paths still recreate it to force a refetch. -->
	{#key retry_n}
		<img
			use:settled={[up ?? src, loaded]}
			on:error={on_error}
			on:load={on_load}
			class="fade"
			class:shown={loaded}
			class:cover={g}
			class:crop-top={crop_top}
			class:tiny={tiny}
			style={stack_style}
			alt={m?.name ?? ""}
			src={up ?? media_url(src)}
			srcset={up ? undefined : media_srcset(srcset)}
			sizes={up ? undefined : sizes}
			loading="lazy"
			{...rest}
		/>
	{/key}
{/if}

{#if badge}
	<span class="badge">{badge}</span>
{/if}

	{#if g}
		{#if kind === "audio" || kind === "video"}
			<span class="play-glyph" aria-hidden="true">
			<svg viewBox="0 0 24 24"><path d="M8 5.5v13l11-6.5z" /></svg>
		</span>
		{:else if kind === "document"}
			<!-- On the cover, not the cell: the stack peeks out clean behind them -->
			<span class="filename" style={edge ? `right: ${edge}px; bottom: ${edge}px;` : ""}
				>{m?.name}</span
			>
		{/if}
		{#if pages_badge}
			<span class="pages-badge" style={edge ? `right: ${4 + edge}px;` : ""}
				>{pages_badge}</span
			>
		{/if}
	{/if}

<!-- Nothing is loading over the picture: the placeholder *is* the tile until
     there's something to show. Opaque on the stage (an unloaded <img> would
     otherwise leak its alt text through), theme-coloured, and quiet — a slow
     sweep, and a spinner only once slow is honest. In `grid` it is see-through
     and *wordless*: the member's own tile plus the arrival sweep is the claim
     (`lens.js`'s `tile_wait` says which state it is; `docs/ui/plan.md`:
     form carries the meaning; words are for what a person must read), where
     the stage keeps its sentences — a person there is reading, not scanning
     a grid. -->
{#if warming}
	<span class="ring holding" aria-hidden="true"></span>
{/if}

{#if wait !== "none"}
	<div
		class="place"
		class:grid={g}
		class:soft={as === "audio"}
		class:sweep={(g ? wait === "deriving" : wait === "quiet") && as !== "audio"}
		aria-hidden={g && wait !== "refused" ? "true" : undefined}
	>
		{#if wait === "refused"}
			<button class="hint retry" on:click|stopPropagation={retry}>
				Couldn't load — retry
			</button>
		{:else if !g && building}
			<span class="hint">Building…</span>
		{:else if !g && slow}
			<span class="ring" aria-hidden="true"></span>
		{/if}
	</div>
{/if}

<style>
	/* The video is not here any more: `Player.svelte` owns the element and its
	   own box, so this list is the pictures and the reader. A sound has no
	   element of its own to draw at all — its face is `@comps/Waveform`'s. */
	img,
	object {
		object-fit: contain;
		width: 100%;
		height: 100%;
	}
	/* A sound's tile is its transport, filling the cell: the strip's wave is the
	   elastic part of that row (`@comps/Player`'s `.wavebox`). */
	.audio {
		display: block;
		width: 100%;
		height: 100%;
		min-height: 0;
	}
	.audio :global(.player) {
		width: 100%;
		height: 100%;
	}
	.doc-open {
		position: relative;
		display: block;
		width: 100%;
		height: 100%;
		padding: 0;
		margin: 0;
		border: none;
		background: none;
		cursor: pointer;
		color: #fff;
	}
	.doc-open img {
		object-fit: contain;
		width: 100%;
		height: 100%;
	}
	.doc-pill {
		position: absolute;
		left: 50%;
		bottom: 16px;
		transform: translateX(-50%);
		padding: 6px 14px;
		background: #000a;
		border-radius: 999px;
		font-size: 0.9em;
		white-space: nowrap;
		pointer-events: none;
	}
	.badge {
		position: absolute;
		right: 4px;
		bottom: 4px;
		padding: 0 4px;
		font-size: 0.8em;
		font-weight: bold;
		color: #fff;
		background: #000a;
		border-radius: 3px;
		pointer-events: none;
	}
	/* Top corner: the bottom belongs to the filename strip and duration */
	.pages-badge {
		position: absolute;
		right: 4px;
		top: 4px;
		padding: 0 4px;
		font-size: 0.8em;
		font-weight: bold;
		color: #fff;
		background: #000a;
		border-radius: 3px;
		pointer-events: none;
	}
	/* Grid tiles are shaped to the media (clamped), so cover only ever crops
	   past the clamp — the stage keeps contain. */
	img.cover {
		object-fit: cover;
	}
	img.cover.crop-top {
		object-position: 50% 0;
	}
	/* Never upscaled: shown at its own size, on a card */
	img.cover.tiny {
		object-fit: scale-down;
		padding: 12px;
		background: var(--background-alt);
	}
	img.fade {
		transition: opacity 0.25s ease;
	}
	img.fade:not(.shown) {
		opacity: 0;
		/* No transition on the way down: a failed ask must not fade out —
		   a half-painted torn-image mark is still a mark. The landing still
		   eases in (the `.shown` side owns the transition). */
		transition: none;
	}
	/* `--place-bg`/`--place-fg` let a host pick the placeholder's key: the
	   grid takes the page's, the lightbox's black stage its own. */
	.place {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		overflow: hidden;
		color: var(--place-fg, var(--text-muted));
		background: var(--place-bg, var(--background));
	}
	/* A grid tile is not the stage: its placeholder is a word over the
	   member's own tile, not an opaque sheet over the cell. */
	.place.grid {
		background: transparent;
	}
	/* **A sound's wait is a word, never a sheet.** Its tile is its *transport*,
	   and the face is drawn in it: taking the one control a cold sound still
	   has — to be played — because its peaks are being built would be a worse
	   bug than the silence this placeholder exists to end. So the wait is drawn
	   over, not put down: nothing behind it is hidden, and only the retry (the
	   refusal's own ask) takes the pointer. */
	.place.soft {
		background: transparent;
		pointer-events: none;
	}
	.place.soft .retry {
		pointer-events: auto;
	}
	/* …and the member's own mark sits at the cell's centre, so the wait word
	   takes the foot of the tile: the two are a tile and a word, never a word
	   behind a glyph. In the field's 34–46px cells there is no room for both
	   — the tile is its own mark and the browse grid says the state. */
	.place.grid .hint {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 6px;
	}
	:global(.field) .place.grid .hint {
		display: none;
	}
	/* The field is hundreds of 34–46px cells on screen at once (`Field.svelte`'s
	   window): motion there is noise and paint for nothing — the static glyph
	   *is* the claim, and the field says its state in the head line. */
	:global(.field) .place.grid.sweep::before {
		animation: none;
		opacity: 0;
	}
	.place.sweep::before {
		content: "";
		position: absolute;
		inset: 0;
		background: linear-gradient(
			105deg,
			transparent 30%,
			currentColor 50%,
			transparent 70%
		);
		opacity: 0.18;
		transform: translateX(-100%);
		animation: sweep 1.6s ease-in-out infinite;
	}
	@keyframes sweep {
		to {
			transform: translateX(100%);
		}
	}
	.hint {
		position: relative;
		max-width: 90%;
		background: none;
		border: none;
		padding: 0;
		font-size: 0.85em;
		text-align: center;
		color: inherit;
	}
	.retry {
		cursor: pointer;
		text-decoration: underline;
	}
	.retry:hover {
		filter: brightness(1.4);
	}
	.ring {
		position: relative;
		width: 22px;
		height: 22px;
		opacity: 0.7;
		border: 2px solid currentColor;
		border-top-color: transparent;
		border-radius: 50%;
		animation: spin 0.8s linear infinite;
	}
	/* Over the held frame while the next warms — in a corner, covering nothing */
	.ring.holding {
		position: absolute;
		right: 10px;
		bottom: 10px;
		color: var(--place-fg, var(--text-muted));
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.place.sweep::before {
			animation: none;
			opacity: 0;
		}
		img.fade {
			transition: none;
		}
	}
	/* The tile IS the content, not an overlay on it — so it fills its cell
	   the way the <img> above does, instead of positioning itself against
	   whatever ancestor happens to be positioned. It used to be `absolute;
	   inset: 0`, and in a host that gave it no positioned box (the rail's
	   near misses) it escaped to the room's own `.main` and covered the
	   whole screen with one grey "untitled" card. */
	.binary {
		width: 100%;
		height: 100%;
		box-sizing: border-box;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 8px;
		padding: 16px;
		text-align: center;
		background: var(--background-alt);
		border: 1px solid var(--border);
		color: var(--text-main);
	}
	.binary .file-icon {
		width: 40px;
		height: 40px;
		color: var(--text-muted);
		flex-shrink: 0;
	}
	.binary .name {
		font-size: 0.95em;
		color: var(--text-bright);
		word-break: break-word;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.binary .meta-line {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 0.8em;
		color: var(--text-muted);
		max-width: 100%;
	}
	.binary .chip {
		padding: 1px 6px;
		border-radius: 3px;
		background: var(--background);
		text-transform: uppercase;
		letter-spacing: 0.04em;
		font-size: 0.85em;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.binary .size {
		white-space: nowrap;
	}
	/* **The mark is a fraction of its cell, never a fixed box.** A grid cell
	   in the field is 34–46px; a 48px circle overflowed it and the 22px
	   triangle filled it, so the tile read as a play button with a picture
	   behind it. At a browse cell's 170px+ the cap restores the old mark
	   exactly — this only changes what a small cell gets. */
	.play-glyph {
		position: absolute;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		display: flex;
		align-items: center;
		justify-content: center;
		width: 62%;
		max-width: 48px;
		aspect-ratio: 1;
		border-radius: 50%;
		background: #000a;
		color: #fff;
		pointer-events: none;
	}
	/* A drawn triangle, never the `▶` glyph it used to be (a dingbat renders in
	   whatever face the platform picks); the same path tavla's band draws.
	   Same fraction, same cap: 46% of the circle is the old 22px at 48px. */
	.play-glyph svg {
		width: 46%;
		max-width: 22px;
		height: auto;
		margin-left: 3px;
		fill: currentColor;
	}
	.filename {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		padding: 4px 6px;
		font-size: 0.8em;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: #fff;
		background: #000a;
		pointer-events: none;
	}
	/* **Words need a box to be read in.** The cell that mounts this tile sets
	   `container-type: inline-size` (`Field.svelte`), so the marks are judged
	   by the cell's own width, not the window's: below 96px the duration, the
	   page count, the filename and the document's own button word are dropped
	   and the picture (plus its kind) carries the cell. Nothing else sets a
	   container, so a stage or a shelf keeps every word — the big view is not
	   touched by this rule. */
	@container (max-width: 96px) {
		.badge,
		.pages-badge,
		.filename,
		.doc-pill {
			display: none;
		}
	}
</style>
