/**
 * The shell's surface, pinned where it can be (docs/ui/plan.md §Owed):
 *
 *   SHELL-2   identity is live, and the launcher is where an island reaches
 *             both of its doors — Settings, and the search
 *   SHELL-6   Back closes the search, like it closes the launcher
 *   SHELL-7   the launcher's dialog contains the machine, and the island
 *             behind a takeover is `inert`
 *   SHELL-12  one number and one default, in both places
 *
 * web's `node --test` has no DOM lane (`docs/app_testing.md` lane 3 is still
 * a plan), so these read the files that own the rules — `lint_islands.test.js`
 * next door is the precedent for a source guard, and it exports
 * `strip_comments`, so a commented-out button is not mistaken for a live one.
 * What this cannot prove is the wiring in a browser — that the inert island
 * really leaves the tab order, that Back really reaches `on_pop` — and it does
 * not pretend to. When lane 3 lands, these shrink to the parts a browser
 * cannot see.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { strip_comments } from "../../lint_islands.js";
import { KNOBS, start, pose } from "../../common/utils/chrome.js";

const code = (rel) => strip_comments(readFileSync(new URL(rel, import.meta.url), "utf8"));
const raw = (rel) => readFileSync(new URL(rel, import.meta.url), "utf8");

const identity = code("../../common/comps/Identity.svelte");
const search = code("../../common/comps/Search.svelte");
const drawer = code("../../common/comps/Drawer.svelte");
const machine = code("../../common/comps/Machine.svelte");
const chrome = code("../../common/comps/Chrome.svelte");
const optics = raw("../../common/optics/styles/index.css");
const water = raw("../../common/optics/styles/water.css");
const shell = code("./Shell.svelte");
const shelljs = code("./shell.js");
const home = code("./Home.svelte")
/** **The room under *you*** — the one component both pages mount, and where the
 *  sound slot’s presses are wired (`Screens.svelte`). */
const slot = code("./Screens.svelte");
// the screen pose's own drawing — the room and the four drawings it composes,
// read as one source so a rule that moved between them is still the pose's
const vidni_stage = [
	"./Vidni.svelte",
	"./VidniStage.svelte",
	"./VidniGear.svelte",
	"./VidniTransport.svelte",
	"./VidniSheet.svelte",
	"./VidniNowPlaying.svelte",
]
	.map((rel) => code(rel))
	.join("\n");
const vidni_rules = code("./vidni.js");

test("identity's doors are live, and the launcher is where an island reaches them (SHELL-2)", () => {
	// The card's second door is the search now, wired to the store the shell
	// binds (`@stores/chrome::search$`) — not the key it used to carry. The
	// mutation that matters: a card with no live act, or one that sets a flag
	// nothing reads.
	assert.match(
		identity,
		/<button\b[^>]*on:click=\{open_search\}/,
		"the card opens the chrome's search"
	);
	assert.match(identity, /aria-label="Search"/, "…and it says what it is");
	// A <button>, never an <a>: there is no page to go to.
	assert.ok(!/<a\b[^>]*open_search/.test(identity), "the search is not an anchor");

	// **Absent where there is nothing to open.** Only the shell mounts the
	// overlay, so a card behind an app's own door must not draw a dead button.
	assert.match(
		identity,
		/\{#if IN_SHELL\}(?:(?!\{\/if\})[\s\S])*?aria-label="Search"(?:(?!\{\/if\})[\s\S])*?\{\/if\}/,
		"the search act is drawn only inside the shell"
	);

	// …and the way out left the card, which had become the one place every
	// island wore a key. It lives on the account page now (checked next door,
	// in `identity.test.js`).
	assert.ok(!/logout/.test(identity), "no sign-out on the card");

	// Shell mounts the card inside the launcher's open branch; the bounded gap
	// keeps it from matching some later, unrelated `<Identity />`.
	assert.match(
		shell,
		/\{#if !home && open\}(?:(?!\{\/if\})[\s\S])*?<Identity\s*\/>/,
		"the card mounts in the launcher"
	);

	// One card, three mounts — the answer to "how do I get out" — and the dead
	// `variant="chrome"` popover is gone rather than left looking supported.
	for (const [name, src] of [
		["Shell.svelte", shell],
		["Home.svelte", home],
		["Drawer.svelte", drawer],
	]) {
		assert.match(
			src,
			/import Identity from "(\.\/|@comps\/)Identity\.svelte"/,
			`${name} imports the card`
		);
		assert.match(src, /<Identity\s*\/>/, `${name} mounts it`);
	}
	assert.ok(!/variant=/.test(identity), "Identity has no dead variant prop");
	assert.ok(!/variant="(chrome|panel)"/.test(shell + home + drawer), "no call site keeps one");
});

test("Back closes the search, like it closes the launcher (SHELL-6)", () => {
	// The launcher is the model (`Shell.svelte`): push on open, read the state
	// on `popstate`, clear the flag in place on a tap/Escape.
	assert.match(
		shell,
		/history\.pushState\(\{ \.\.\.history\.state, overlay: true \}/,
		"the launcher still pushes its entry"
	);
	assert.match(
		search,
		/history\.pushState\(\{ \.\.\.history\.state, search: true \}/,
		"the search pushes one on open"
	);
	assert.match(search, /<svelte:window[^>]*on:popstate=\{on_pop\}/, "…and listens for Back");
	assert.match(search, /open = !!history\.state\?\.search/, "the state it lands on is the answer");
	assert.match(search, /delete s\.search/, "Escape/×/a row clear the flag in place");
	// Closing in place (not history.back()) is what keeps a later Back a real
	// Back — the same shape as `Shell.svelte`'s close_overlay.
	assert.match(search, /history\.replaceState\(s, "", location\.href\)/);
});

test("a door out of the launcher closes it, and Back brings it back", () => {
	// The bug: Settings is an `<a>` in the identity card, so its click is the
	// shell's — delegator → `cross` → `move` — and nothing told the launcher. It
	// stood open over the island it landed on (a settings page wearing the gears
	// and the card), and Back, which lands on the entry the launcher pushed,
	// left it there: the pose outlived the page it was opened over.
	//
	// The order inside `move` is the contract, not style. `close_overlay`
	// replaces the state of whichever entry is *current*, so a close before
	// `navigate` would strip the `overlay` flag from the launcher's own entry and
	// Back would land somewhere the launcher never was; announced after it, the
	// new entry has no flag to clear and the launcher's keeps its own — which is
	// what keeps Back from a door you took out of the launcher a real Back, the
	// same shape as Back from a gear you launched from it.
	const move = shelljs.slice(
		shelljs.indexOf("const move ="),
		shelljs.indexOf('addEventListener("shell:navigate"')
	);
	assert.match(
		move,
		/navigate\(to, opts\)[\s\S]*shell:moved/,
		"the move announces itself, once the URL has moved"
	);
	assert.ok(!/delete s\.overlay/.test(move), "and edits no history entry");

	assert.match(shell, /const on_moved = \(\) => close_overlay\(\)/, "the chrome closes with it");
	assert.match(shell, /addEventListener\("shell:moved", on_moved\)/, "…hearing the one announcement");
	assert.match(
		shell,
		/removeEventListener\("shell:moved", on_moved\)/,
		"…and unlistening on destroy"
	);
});

test("the launcher's dialog contains the machine, not just its backdrop (SHELL-7)", () => {
	// One dialog declaration, on the wrapper — the veil is inside it, not one.
	assert.equal((shell.match(/role=\{open \? "dialog"/g) ?? []).length, 1);
	assert.equal((shell.match(/aria-modal=/g) ?? []).length, 1);
	assert.ok(!/class="veil"[^>]*role=/.test(shell), "the backdrop no longer wears the role");

	const open_at = shell.indexOf('class="takeover"');
	const close_at = shell.indexOf("</div>", shell.indexOf("<Search"));
	const inside = shell.slice(open_at, close_at);
	assert.match(inside, /<Machine\b/, "the machine is inside the wrapper");
	assert.match(inside, /<Search\b/, "…and the chrome's search, over it");

	// The page behind comes out of the tree while a takeover is up.
	assert.match(
		shell,
		/getElementById\("island"\)\?\.toggleAttribute\("inert", open \|\| \$search\$\)/,
		"#island is inert while the launcher or the search owns the screen"
	);
});

test("the machine's side default is the one the shell ships (SHELL-12)", () => {
	const declared = machine.match(/export let side = "(\w+)"/);
	assert.ok(declared, "Machine declares a side default");
	const shipped = shell.match(
		/localStorage\.getItem\("machine_side"\)\)\s*===\s*"(\w+)"\s*\?\s*"(\w+)"\s*:\s*"(\w+)"/
	);
	assert.ok(shipped, "Shell reads the localStorage judge and names both sides");
	assert.equal(shipped[1], shipped[2], "the value tested for is the value selected");
	assert.equal(
		declared[1],
		shipped[3],
		`Machine defaults "${declared[1]}" while Shell ships "${shipped[3]}"`
	);
});

test("chrome.md states the pitch @utils/chrome implements (SHELL-12)", () => {
	// The doc names the settled pitch twice: a sentence ("settled at **Npx**")
	// and the knobs list ("pitch N, sliver …"). The audit found the list at 20
	// while the code and the sentence said 15. This reads claims, not prose: a
	// rewrite that keeps the numbers keeps passing.
	const doc = raw("../../../docs/ui/chrome.md");
	const claims = [
		...doc.matchAll(/settled at \*\*(\d+)px/gi),
		...doc.matchAll(/pitch\s+(\d+)\s*,/gi),
	].map((m) => Number(m[1]));
	assert.ok(claims.length >= 2, "chrome.md still names the pitch (" + claims.length + " claims)");
	for (const n of claims)
		assert.equal(n, KNOBS.pitch, "chrome.md says pitch " + n + ", @utils/chrome says " + KNOBS.pitch);
});

test("the chrome's search is Ctrl-K, and Ctrl-F stays the browser's", () => {
	// `on_key` is the whole keymap, so read it whole: the mutation that matters
	// is any handler that takes `f` back (a `preventDefault` on the browser's
	// own find) or a key that does not open the overlay.
	const on_key = shell.slice(shell.indexOf("function on_key"), shell.indexOf("// ── the search ──"));
	assert.match(
		on_key,
		/\(e\.ctrlKey \|\| e\.metaKey\) && !e\.altKey && !e\.shiftKey && e\.key\?\.toLowerCase\(\) === "k"/,
		"Ctrl-K (⌘K) opens the chrome's search"
	);
	assert.match(on_key, /open_search\(\)/, "…which is the chrome's search store");
	assert.ok(
		!/toLowerCase\(\)\s*===\s*"f"/.test(on_key) && !/key\s*===\s*"f"/.test(on_key),
		"nothing in the shell answers f: the browser's find is not ours to take"
	);
	// …and the other door that opens it is the identity card's magnifier, which
	// writes that same store: the shell binds it, and the overlay itself draws
	// no field of its own (`Search.svelte` lost the launcher's).
	assert.match(shell, /bind:open=\{\$search\$\}/, "the shell binds the store to the overlay");
	assert.ok(!/\blauncher=/.test(shell + search), "nothing passes a launcher flag any more");
	assert.ok(!/class="field"/.test(search), "the launcher draws no search field");
	assert.match(search, /e\.key === "Escape"/, "Escape still closes it");
	// No island keeps an `f` binding of its own either (chunk's private Ctrl-F
	// was the one, and its comment says so where a reader would look).
	const views = raw("../chunk/pages/Views.svelte");
	assert.match(views, /Ctrl-K/, "chunk's note names the key that answers it");
	// …and the docs say the same thing, in both places a person reads them.
	for (const doc of [raw("../../../docs/ui/plan.md"), raw("../../../docs/ui/chrome.md")]) {
		assert.match(doc, /Ctrl-K/, "the docs name Ctrl-K");
		assert.ok(
			!/Ctrl-F (anywhere|—|overlay|is the search|or the launcher)/.test(doc),
			"no doc says Ctrl-F opens the chrome's search"
		);
	}
});

test("an outside landing keeps the island's front beneath it", () => {
	// A notice's tap, a deep link and a shared link arrive with no history of
	// their own — the bridge marks the anchor it clicks (`app/src/bridge.js`,
	// `talebox://open`), and the shell pushes the island's **front** (the
	// registry's `prefix`, the URL it really renders) under the target, so Back
	// walks home → front → surface and only leaves the app after the chain. The
	// delegator's two roads are the whole distinction: the marked anchor is an
	// outside landing, every other link is internal navigation and takes the one
	// move (a row's tap already has the list beneath it).
	assert.match(shelljs, /if \(a\.dataset\.landing\) return void land_outside\(to\);/);
	assert.match(shelljs, /const to = url\.pathname \+ url\.search \+ url\.hash;/);
	assert.match(shelljs, /\bcross\(to\);/);
	// The front is the registry's own answer, never a path invented here…
	assert.match(shelljs, /const front = entry\?\.prefix \?\? url\.pathname;/);
	// …pushed under `hold` (one swap, not two) with the target on top, and never
	// replaced — a replace is exactly what makes Back leave the app.
	assert.match(shelljs, /hold\(\(\) => navigate\(front, \{ state: history\.state \}\)\);/);
	assert.match(shelljs, /await cross\(target\);/);
	assert.ok(!/replaceState/.test(shelljs), "a landing never replaces an entry");
	// **The one suppression**: the app already on the target's *place* — the
	// registry entry's own screen mark in `history.state`, or the front the target
	// itself is — does nothing, and the invariant it rests on is written beside
	// the landing.
	assert.match(
		shelljs,
		/const on_place = entry\?\.screen \? history\.state\?\.\[entry\.screen\] != null : target === front;/
	);
	assert.match(shelljs, /if \(target === here && on_place\) return;/);
	// …and the registry's surface key is tavla's own screen key, not a drift.
	const registry = code("../../common/stores/registry.js");
	const screens = code("../tavla/lib/screens.js");
	assert.equal(
		registry.match(/screen: "([^"]+)"/)?.[1],
		screens.match(/export const SCREEN = "([^"]+)"/)?.[1],
		"the shell reads the screen key tavla writes"
	);
	// …and the invariant it rests on is written down beside the landing (a
	// comment, so the raw file, not the stripped source).
	assert.match(raw("./shell.js"), /no surface entry without its ancestors beneath it/);
});

test("the parked corner is the island's, and the vocabulary follows it", () => {
	// The decree names the corner the registry asks for (docs/ui/chrome.md,
	// "the notch discipline"). The machine reads its entry and stands the
	// launcher's hitbox there; the playground's chrome takes the same side as a
	// prop, so the reference implementation cannot drift from the live one.
	assert.match(machine, /\$: corner_right = entry\?\.corner === "right"/, "Machine asks the entry");
	assert.match(machine, /class:right=\{corner_right\}/, "…and puts its hitbox on the right");
	assert.match(chrome, /export let corner = "left"/, "Chrome declares the side");
	assert.match(chrome, /class:right=\{corner === "right"\}/, "…and rides it as a class");
	// One vocabulary: the three notch classes live in the shared sheet, and the
	// sideways one follows the body hook the loaders write — never a second,
	// hand-rolled set inside an island.
	assert.match(
		optics,
		/body\[data-gear-corner="right"\] \.notch-clear/,
		"the sheet follows the body hook"
	);
});

test("the hand reads the ramp's floor, never its narrow end (SHELL-14)", () => {
	// A `devicePixelRatio` share was baked, judged on the phone and taken off
	// (owner, 2026-10-05: *we went a little too hard on the dpr* … *take that
	// DRP scaling off*). A browser reports density, never the size of the
	// screen, so what stands is the half that needs no proxy: a finger does not
	// read the narrow end of a desk's ramp, and the desk reads what it always
	// did. The ladder's rungs are gone with it — a `dppx` query left in the
	// sheet would be the correction creeping back.
	assert.match(
		optics,
		/html \{\s*font-size: min\(15px \+ 0\.25vw, 19px\);\s*\}/,
		"the desk's ramp stands as it was"
	);
	assert.match(
		optics,
		/@media \(pointer: coarse\) \{\s*html \{\s*font-size: max\(17px, min\(15px \+ 0\.25vw, 19px\)\);\s*\}\s*\}/,
		"…and a coarse pointer floors at 17px"
	);
	assert.ok(!/min-resolution|dppx/.test(optics), "no density ladder is left behind");
});

test("a surface built from the hue is not declared at the document root alone", () => {
	// A custom property is substituted where it is *declared*, and inherits as the
	// colour it became — so a token built from `var(--h)` under `:root` alone
	// freezes at `<html>`'s hue. `<html>`'s `--hue-offset` is a *door's*
	// (`:root { --hue-offset: N }`, each app's own sheet), and in the shell it is
	// whichever island's bundle injected one last: chunk's drawer and breadcrumb
	// wore tavla's 45 that way, invisible at `-2`'s 13% alpha on a desk and plain
	// at `-1`'s 80% on a phone (owner, 2026-10-06: *the touch makes everything
	// here in chunk blueish*). The tilt is written on `.hue-scope`
	// (`@stores/islands`, `water.css`'s own block), so a root block says both.
	// `.darkroom` is exempt by this rule's shape and rightly: it is a *body*
	// class, so it is already the element the tilt is written on.
	let read = 0;
	for (const [name, sheet] of [
		["index.css", optics],
		["water.css", water],
	]) {
		const lines = sheet.split("\n");
		lines.forEach((line, i) => {
			if (!/^\s*--[\w-]+:.*var\(--h\)/.test(line)) return;
			let at = i;
			while (at > 0 && !/\{\s*$/.test(lines[at])) at--;
			// The selector may be continued from the line above (`:root,` / `.hue-scope {`) —
			// and only then: anything else up there is a comment or a neighbour.
			const above = (lines[at - 1] ?? "").trimEnd();
			const selector = `${/,\s*$/.test(above) ? above + " " : ""}${lines[at].trim()}`;
			if (!/:root|\bhtml\b/.test(selector)) return; // a nested surface, not the root
			read++;
			assert.match(
				selector,
				/\.hue-scope/,
				`${name}: ${selector} must be redeclared where the tilt is written`,
			);
		});
	}
	assert.ok(read >= 2, `the scan read ${read} root blocks built from --h — both themes`);
});

test("the sheet covers the machine while it moves, too (SHELL-13)", () => {
	// `Gears` raises its own box above the island's 1 for the length of an
	// entrance or a glide (`.gears-box.above`, z 2): a gear crossing the
	// sheet's edge mid-flight shouldn't be sliced by it. Home is the one pose
	// where that is backwards — there the sheet is exactly what covers the
	// machine, so a gear lifted over it is pasted on the cards: drawn over the
	// strips as they scroll up, and taking the taps under it, for the whole of
	// a staggered entrance (`docs/ui/chrome.md`, "one machine, four poses";
	// owner, 2026-10-05). The shell answers the class with `auto`, and this is
	// the sentence a next reader would delete.
	const sheet = code("./shell.scss");
	const hero = sheet.match(/#chrome \.gears-box \{(?:(?!\n\t\}).)*/s);
	assert.ok(hero, "the home pose still declares the hero's box");
	assert.match(
		hero[0],
		/&\.above \{\s*z-index: auto;?\s*\}/,
		`the hero may not raise itself over the island: ${hero[0]}`
	);
	// …and the island is still the one that covers it, at z 1
	assert.match(sheet, /#island \{[\s\S]*?z-index: 1;/, "the island still rides above the hero");
	// …while the rule the raise exists for is still in `Gears`, for the poses
	// where an overlay's gear crosses an island's content
	assert.match(
		code("../../common/comps/Gears.svelte"),
		/\.gears-box\.above \{\s*z-index: 2;?\s*\}/,
		"the raise itself stays"
	);
});

test("a dive takes home's paper with it — the shell owns the pose", () => {
	// The owner's report (2026-11-02): *the zoom in animation from home is not
	// covering the .sheet sometimes*. Home's layers are inverted on purpose
	// (`shell.scss`, `body[data-island="talebox"]`): the machine is the ground
	// and the sheet is the paper that scrolls up over it — so at whatever
	// offset the paper happens to be, its edge, its cards and its shadow sit in
	// front of the part of the growing gear that has reached them. A dive is
	// the one moment that is wrong, and a dive is the shell's event, so the
	// shell owns the state: `data-dive` on <body>, the one element both roots
	// agree on (`@stores/islands` writes `data-island` there for the same
	// reason).
	//
	// The mutations that matter: drop the pose and the paper stays over the
	// gear; set it on a *refused* dive and home's sheet blinks out for a trip
	// that never happened; fail to clear it and a lost mount leaves a
	// sheet-less home for good.
	assert.match(shell, /let diving = false;/, "the shell holds the pose");
	assert.match(
		shell,
		/document\.body\.toggleAttribute\("data-dive", diving\)/,
		"…and writes it where the stylesheet can read it"
	);
	assert.equal(
		(shell.match(/diving = true/g) ?? []).length,
		1,
		"one place starts a dive — a second would be a second dive"
	);
	const on_dive = shell.slice(
		shell.indexOf("function on_dive_from_home"),
		shell.indexOf("let diving")
	);
	assert.match(
		on_dive,
		/if \(machine\?\.dive_from\?\.\(e\.detail\)\) diving = true;/,
		"only a dive that really started takes the paper"
	);
	assert.match(on_dive, /shell:cross/, "a refusal is still the ordinary crossing");
	// The two ends. The arrival is the ordinary one; the landing is the one a
	// lost mount has (the gear recedes even when the island never announced).
	assert.match(shell, /\$: if \(!home\) diving = false;/, "arrival clears the pose");
	assert.match(machine, /dispatch\("dived"\)/, "the machine announces the landing");
	assert.match(
		shell,
		/on:dived=\{\(\) => \(diving = false\)\}/,
		"…and the shell clears the pose on it"
	);
});

test("the stylesheet answers the dive pose, on home only, and trades no layers", () => {
	// `shell.scss`'s `body[data-island="talebox"][data-dive]` block: the sheet
	// is withdrawn on the dive's own clock (`Machine`'s `dv.T`) so there is
	// nothing left to be painted over the gear, at any sheet offset — the
	// owner's *sometimes*, made impossible rather than less likely.
	const sheet = code("./shell.scss");
	const rule = sheet.match(/body\[data-island="talebox"\]\[data-dive\][^{]*\{([^}]*)\}/);
	assert.ok(rule, "the dive pose has a rule");
	assert.match(rule[0], /#island \.sheet/, "…and it is home's sheet it withdraws");
	assert.match(rule[0], /opacity: 0;/, "the paper goes");
	assert.match(
		rule[0],
		/transition: opacity var\(--dive-t\)/,
		"…on the dive's own clock, not a timer of its own"
	);
	assert.match(sheet, /--dive-t: 0\.4s;/, "the clock is declared once");
	assert.match(machine, /T: reduce\.matches \? 0 : 0\.4,/, "…and it is the dive's own 0.4s");
	// Reduced motion: the dive is a cut there, so the paper cuts with it. A
	// fade would be the only thing moving, and a paper dissolving out from
	// under a still machine is a flash of the strips.
	assert.match(
		sheet,
		/@media \(prefers-reduced-motion: reduce\) \{\s*body\[data-island="talebox"\]\[data-dive\] #island \.sheet \{\s*transition: none;/,
		"reduced motion cuts, never fades"
	);
	// **No z-orders are traded**, and that is the point of the seam: the
	// machine is still under home's paper at rest (`#chrome` static, the hero's
	// raise pinned back to `auto`), and every dive selector is guarded by both
	// the home pose and the dive pose, so no other island can inherit one.
	for (const m of sheet.matchAll(/[^{}\n]*\[data-dive\][^{]*\{/g))
		assert.match(m[0], /body\[data-island="talebox"\]\[data-dive\]/, `unguarded: ${m[0]}`);
	const home = sheet.match(/body\[data-island="talebox"\] \{([\s\S]*?)\n\}/);
	assert.ok(home, "home's pose is still declared as one block");
	assert.match(home[1], /#chrome \{\s*position: static;/, "the chrome is still home's ground");
	assert.match(home[1], /z-index: auto;/, "…with no z of its own to trap the machine in");
	// …and the base, non-home layering is exactly what it was
	assert.match(
		sheet,
		/#chrome \{\s*position: fixed;\s*inset: 0 0 auto 0;\s*z-index: 5;/,
		"the non-home chrome layer is untouched"
	);
	assert.match(
		sheet,
		/#island \{\s*position: relative;\s*flex: 1;\s*min-height: 0;\s*contain: layout paint;/,
		"…and so is the island's"
	);
});

test("the shell's height has a floor, so an island can never be shorter than the screen", () => {
	// The owner's report (2026-11-02): *the desktop talebox-app cannot scroll
	// at all* — connected, while the same build scrolls in Firefox. Every
	// island scrolls a box that is `position: absolute; inset: 0;
	// overflow: auto` — chunk's `.main`, `.doc` (`index.css`), vreji's
	// `.room`, `main.tavla` — and such a box is *exactly as tall as the island
	// it fills*, so it scrolls if and only if the island is the screen. Which
	// makes one chain the whole of the app's scroll: the viewport → `body` →
	// `#island` → the island's own scroller. The link that keeps it from
	// resolving *short* is `body`'s `min-height: 100dvh` over `height: 100%`:
	// the percentage is a guess about `html` (the first thing an embedded view
	// can disagree with — the app builds its own window, `visible` off on the
	// autostart road), and the `dvh` floor is the answer that owes no other
	// element anything. Delete it and a webview that laid the page out too
	// early leaves `#island` no height to be `flex: 1` of, every scroller in
	// every island at `0`, and only `overflow: hidden` between the eye and the
	// content. Measured in webkit2gtk 2.54 with the app's own page: the chain
	// resolves, `#island` is 800 of an 800px viewport and `.doc` scrolls
	// 5169/800 by a real wheel — so this test is the sentence a next reader
	// would delete, and `web/e2e/pixels/scroll.mjs` is the same claim in a
	// browser.
	const sheet = code("./shell.scss");
	const body = sheet.match(/\nbody \{(?=\n\tdisplay: flex;)([\s\S]*?)\n\}/);
	assert.ok(body, "the shell's body rule is still one block");
	assert.match(body[1], /display: flex;/, "the page is a column");
	assert.match(body[1], /height: 100%;/, "…whose height is the viewport's by percentage");
	assert.match(
		body[1],
		/min-height: 100dvh;/,
		"…with the viewport as a floor no other element has to have resolved"
	);
	assert.match(body[1], /overflow: hidden;/, "and the page itself never scrolls");
	const island = sheet.match(/\n#island \{([\s\S]*?)\n\}/);
	assert.ok(island, "the island is still one block");
	assert.match(island[1], /flex: 1;/, "the island takes the rest of the column");
	assert.match(island[1], /min-height: 0;/, "…and may shrink below its content");
	assert.match(island[1], /overflow: hidden;/, "…and clips rather than scrolls");
	// The other end of the chain: the box each island actually scrolls. A
	// document island's is `index.css`'s `.doc`; it is `absolute` precisely
	// because "the percentage-height chain from `#island`'s flex height" must
	// not collapse (`index.css`'s own words) — the same chain this test pins.
	assert.match(
		optics,
		/\.doc \{\s*position: absolute;\s*inset: 0;\s*overflow: auto;/,
		"a document island scrolls a full-island box"
	);
	// …and home is the one pose where the *document* is the scroller
	assert.match(sheet, /body\[data-island="talebox"\] \{\s*overflow-y: auto;/, "home scrolls the page");
});

test("the chrome arms only what can be tapped, so home's wheel reaches the page", () => {
	// The owner's report (2026-11-16): *I can scroll with PgUp/PgDn on the
	// desktop app, it's the mouse scroller that's broken.* `#chrome` is a fixed
	// layer standing over the island's top edge — and over the whole machine
	// band home opens on — so every element in it that is `pointer-events: auto`
	// is a thing the pointer lands on *instead of* the page. The rule that arms
	// the tappable ones said `:is(a, button)`, which also armed the machine's
	// **frame**: an `<a>` with no `href` wherever it goes nowhere (`Gears`'s own
	// `gears/Frame.svelte`: "inert without an `href`") — and on home it is
	// exactly that, because `Shell.svelte` hands the hero no `frame_href`. The
	// inert frame wrapped the band the racks paint, and home's one scroller *is*
	// the document: a wheel over the machine was the machine's, not the page's,
	// while PgUp/PgDn never hit-tests and went on scrolling — the report's own
	// asymmetry. `[href]` is the machine's spelling of the same rule (its
	// `.frame[href]` is armed, its href-less frame is not), so the shell agreeing
	// with it costs nothing and rules nothing new.
	const sheet = code("./shell.scss");
	const host = sheet.slice(sheet.indexOf("#chrome {"), sheet.indexOf("#chrome .gears-box"));
	assert.ok(host, "the chrome's host rule is still one block");
	assert.match(host, /pointer-events: none;/, "…which is still transparent by default");
	assert.match(
		host,
		/:is\(a\[href\], button, input, textarea, select, summary\)/,
		"the chrome arms an anchor that goes somewhere, and every control in it — text fields and a disclosure's summary included",
	);
	// **A field in this layer is a control, not a hole in the sheet.** The list
	// was `a[href]` and `button` — "what you can actually tap" — and it did not
	// occur to it that a text field is tapped: the cast panel's name and pair
	// fields were click-through, so a press fell to the page behind, the field
	// never took focus and the keys went to the document (the owner, 2026-11-25:
	// *i can't type on the pair text input or on the name input..?*). The chrome's
	// own Ctrl-K search field was dead to a click for the same reason, alive only
	// because `Search.svelte` focuses it itself. The truth is general — a control
	// in this layer must be reachable by the pointer — so the rule names the
	// controls, and this cell is its half of the proof (the lane's click-to-type
	// is the other).
	for (const control of ["input", "textarea", "select", "summary"])
		assert.match(host, new RegExp(`\\b${control}\\b`), `a ${control} in the chrome is armed`);
	assert.ok(!/:is\(a, button\)/.test(host), "…and not every anchor: an href-less one is the frame");
	// …and the machine's overlay already spells it this way, which is what makes
	// the shell's version a hole rather than a difference of opinion.
	assert.match(
		machine,
		/\.frame\[href\]\) \{\s*pointer-events: auto;/,
		"a frame that goes somewhere is armed, and only that one"
	);
	// The href-less case is home's own: the shell passes its hero no `frame_href`.
	const hero = shell.slice(shell.indexOf('variant="hero"'), shell.indexOf("<Machine"));
	assert.ok(hero.length > 0, "home's hero is still where the shell mounts it");
	assert.ok(!/frame_href/.test(hero), "home's hero frame goes nowhere, so nothing may arm it");
});

// ── vidni: the screen pose (docs/vidni.md §3) ──────────────────────────
// The pose is the *shell's*, not an island's, so the guard reads the two
// files that own it: `Shell.svelte` writes `body[data-vidni]` the way it
// writes `data-dive`, `shell.js` mounts no island while a screen is on, and
// the stylesheet pins the room to the darkroom with no furniture. The fade is
// 2 s and the reduced-motion answer is the cut; §5.6.
test("the screen pose is the shell's, on the darkroom, with no furniture", () => {
	const sheet = code("./shell.scss");
	const rule = sheet.match(/body\[data-vidni\] \{([\s\S]*?)\n\}/);
	assert.ok(rule, "body[data-vidni] is the pose's one rule");
	assert.match(rule[1], /background: var\(--background-body\)/, "the darkroom's ground");
	assert.match(rule[1], /#island \{\s*display: none;/, "no island is drawn");
	assert.match(
		shell,
		/document\.body\.toggleAttribute\("data-vidni", screen\)/,
		"the shell writes the pose, the way it writes data-dive",
	);
	assert.match(shell, /<Vidni \/>/, "the screen's whole drawing is Vidni.svelte");
	assert.match(
		shelljs,
		/if \(get\(pose\$\) === "screen"\) return;/,
		"a screen mounts no island and no history seam",
	);
});

test("the screen's fade is 2 s, and prefers-reduced-motion cuts it", () => {
	assert.match(vidni_rules, /FADE = 2000/, "the one clock the fade runs on");
	assert.match(
		vidni_stage,
		/transition: opacity var\(--vidni-fade, 2000ms\) ease-in-out/,
		"one opacity transition over 2 s",
	);
	assert.match(
		vidni_stage,
		/@media \(prefers-reduced-motion: reduce\)[\s\S]{0,200}transition: none;/,
		"the cut is the reduced-motion answer",
	);
});

test("the screen draws the shell's one sound — never a second media element", () => {
	// The brief's §5.3 controls and §3's one-sound rule: pause/play presses the
	// store (`toggle`), the two skips are the room's own session acts
	// (`@stores/screens::rewind`/`skip`, the same acts a hand's skip sends —
	// `docs/vidni.md` §7.3 and the owner's 2026-11-25 report), and no
	// `<audio>`/`<video>` is minted here. The element belongs to `@stores/sound`.
	assert.match(vidni_stage, /from "@stores\/sound"/, "the one store");
	assert.match(vidni_stage, /screen_press\("toggle"\)/, "pause/play is the room's own press");
	assert.match(vidni_stage, /screen_press\("prev"\)/, "skip back is the room's previous song");
	assert.match(vidni_stage, /screen_press\("skip"\)/, "skip forward is the room's next song");
	assert.ok(!/<(audio|video)\b/.test(vidni_stage), "no second element in the pose");
	assert.ok(!/new Audio\b/.test(vidni_stage), "…and no second engine behind it");
	// …and the two steps are one spelling: the session's handler table presses
	// the same functions the screen's buttons do. `@stores/sound`'s table is the
	// card's only surface (`NowPlaying.kt`'s keys land on it too), and **with a
	// screen standing every key is the bar's own press** (`@stores/bar::bar_acts`,
	// `docs/vidni.md` §7.3) — the same fold the screen's arrows ask
	// (`press.js::press_act`), so the phone and the room cannot answer one state
	// two ways; a detached hand keeps `back`/`forward`, the element's own steps.
	const card_table = code("../../common/stores/sound.js");
	assert.match(
		card_table,
		/seekbackward: \(d\) => rewind\(-1, Number\(d\?\.seekOffset\) \|\| 10\)/,
		"the phone's card and the screen share the ±10 s step",
	);
	assert.match(card_table, /read\.acts\.prev\(\)/, "…and attached, the card's ⏮ is the bar's own press");
	assert.match(card_table, /read\.acts\.skip\(\)/, "…and its ⏭ the bar's other");
});

test("the phone's card is tied to the room's fold at the one boot", () => {
	// `@stores/sound` may not import `@stores/bar` — bar.js reads `sound` at its
	// own top level, so the cycle would leave one of the two stores unbuilt — and
	// the seam is therefore installed here, by the one boot that has both. A
	// deleted line is a lock screen naming the palm's paused song while the
	// screen plays another: the bug `@stores/card` exists to stop.
	assert.match(
		shelljs,
		/route_card\(\(\) => \(\{ bar: get\(bar\$\), acts: bar_acts \}\)\)/,
		"the card's words come from the bar's fold",
	);
	assert.match(
		shelljs,
		/bar\$\.subscribe\(\(\) => card_refresh\(\)\)/,
		"…and every echo the bar receives re-says it",
	);
});

/**
 * **"Played out" is one answer, and it is the element's** (`docs/vidni.md` §7.3,
 * `@stores/queue::finished`). Both pages that draw the sound — the launcher's
 * corner and home's strip — used to decide the end of a track themselves: Shell
 * compared `position` with `duration` minus the old quarter-second tolerance,
 * and Home its own copy of the same test. A clock cannot tell a track that ran
 * out from a body somebody put at its end (`seek` sets `position` to the
 * duration), so a press on the wave's right edge retired the pill by itself.
 * `finished` reads the element's own `ended`, and `queue.test.js` holds the
 * behaviour cell; these pages are the two call sites, and this is the seam.
 */
test("an item's end is @stores/queue's `finished`, never a page's own clock", () => {
	for (const [name, src] of [
		["Shell.svelte", shell],
		["Home.svelte", home],
	]) {
		assert.match(
			src,
			/import \{[^}]*\bfinished as played_out\b[^}]*\} from "@stores\/queue"/,
			`${name} asks the queue what "played out" is`,
		);
		assert.match(src, /\$: finished = [^;]*played_out\(\$sound\)/, `${name} has no end test of its own`);
		assert.doesNotMatch(
			src,
			/position >= [^;\n]*duration|duration - 0\.25/,
			`${name} compares a clock with a duration again — @stores/queue::finished is the answer`,
		);
	}
	// …and the retirement that follows it is the sound's timer, not a page's:
	// `@stores/sound::retire` is the one place a finished item is let go
	assert.doesNotMatch(shell, /setTimeout\(/, "the shell owns no retirement timer");
	assert.doesNotMatch(shell, /\bretiring\b/, "…and none to clear");
});

/**
 * **The sound slot's three presses are one translation** (`docs/vidni.md` §7.2,
 * §7.3). Which truth a press goes to — a film's own clock, the screen's echo, or
 * the hand's own element — is a rule about the bar, so it lives where a press is
 * translated (`@stores/screens`), and the launcher's pill and home's read it.
 * They were spelled twice, verbatim, and two copies of that rule is how the
 * phone and the TV came to disagree about a film once already.
 */
test("the sound slot's three presses are the store's, read by the one room component", () => {
	// **one owner of the slot** (the owner, 2026-11-27: a list of screens under
	// *you*, the attached one drawn as the bar): the launcher's corner and home both
	// mount `Screens.svelte`, so the presses are wired once
	for (const [name, src] of [
		["Shell.svelte", shell],
		["Home.svelte", home],
	]) assert.match(src, /<Screens\b/, `${name} mounts the room`);
	for (const [name, src] of [
		["Screens.svelte", slot],
	]) {
		assert.match(
			src,
			/import \{[^}]*\bbar_toggle\b[^}]*\} from "@stores\/screens"/,
			`${name} reads the store's transport presses`,
		);
		for (const fn of ["bar_toggle", "bar_seek", "bar_skip", "bar_prev"])
			assert.doesNotMatch(src, new RegExp(`const ${fn} =`), `${name} declares \`${fn}\` again`);
	}
	const store = code("../../common/stores/hand.js");
	for (const fn of ["bar_toggle", "bar_seek", "bar_skip", "bar_prev"])
		assert.match(store, new RegExp(`export const ${fn} =`), `@stores/screens owns \`${fn}\``);
	// …and the channel — a film's own clock, the bed's, or the hand's element —
	// is the fold's one decision (`press.js::press_act`), which this road only
	// spells: no `bar.film` test of its own survives in the press
	assert.match(store, /const act = press_act\(bar_state\(bar\), verb, opts\)/);
	assert.match(store, /if \(act\.channel === "film"\) return Promise\.resolve\(present_toggle\(bar\.device\)\)/);
	assert.match(store, /return Promise\.resolve\(present_step\(act\.seconds, bar\.device\)\)/);
	assert.doesNotMatch(store, /if \(bar\.film\) return/, "a stale `bar.film` branch in the bar's press again");
});

/**
 * **The room's clock is the house's spelling** — `@utils/media::played_pretty`,
 * the one played second every face reads (`Player.svelte`'s strip,
 * `SoundPill`, rilti's bar). Three faces had floored `m:ss` by hand
 * (`cue.js::clock`, `VidniNowPlaying`, `VidniTransport`) and the floors lived at
 * the call sites, so a television could drift a second from the pill behind it
 * and a fix to one spelling was three edits.
 *
 * **The floor is the door's own now, and the dash stays absent**: `clock` adds
 * only the room's `0:00` for a number it cannot read rather than the owner's
 * `—:—` — a room that says "nothing" is worse than a room saying zero.
 * `cue.test.js` holds the behaviour (`clock(61.7)` is `1:01`, a number the owner
 * refuses is `0:00`), and `media.test.js` the floor itself.
 */
test("the room's clock is @utils/media's played second, and never a dash", () => {
	assert.doesNotMatch(vidni_stage, /padStart\(2, "0"\)/, "a Vidni face spells m:ss of its own again");
	assert.match(
		vidni_stage,
		/import \{[^}]*clock_of[^}]*\} from "\.\/cue\.js"/,
		"the room's readout is cue.js's, the one the strip draws",
	);
	// **the barrel and its four subjects, as one text**: the cells below hold a
	// rule (`clock`'s spelling), and the split moved which file writes it
	const cue = ["./cue.js", "./cue_acts.js", "./cue_read.js", "./cue_age.js", "./cue_said.js"].map(raw).join("\n");
	assert.match(
		cue,
		/export const clock = \(seconds\) => played_pretty\(/,
		"cue.js::clock is the house's played second, floored once",
	);
	assert.match(cue, /import \{[^}]*\bplayed_pretty\b[^}]*\} from "\.\.\/\.\.\/common\/utils\/media\.js"/);
	assert.doesNotMatch(cue, /padStart\(2, "0"\)/, "cue.js spells m:ss of its own again");
});

/**
 * **A hand page does not watch its own stage row** (`docs/vidni.md` §7.1,
 * §7.4). The shell mounts one watcher for the page's lifetime, and the store
 * used to subscribe to `stage/{own device}` whatever the pose: a browser that
 * was a screen inside the freshness window still has that row, so a page acting
 * as a hand played that room's bed on its own element — two sounds, one page.
 * The row is a screen's, and the pose is the page's own fact.
 */
test("only a screen page subscribes to its own stage row", () => {
	const store = code("../../common/stores/screen.js");
	const watch = store.slice(
		store.indexOf("export function watch()"),
		store.indexOf("function heard(raw)"),
	);
	assert.ok(watch.length > 0, "watch() is still the one watcher");
	assert.match(watch, /get\(pose\$\) === "screen"/, "the row subscription asks the pose");
	// the door's own word for a read (`common/stores/wire.js::subscribeTo`): the
	// device half says *what* it reads, and the app says which box answers
	assert.equal(
		watch.split("subscribeTo(CHUNK.stage(device)").length - 1,
		1,
		"watch() opens exactly one stage row — the guard has no second road around it",
	);
	const opened = watch.indexOf("subscribeTo(CHUNK.stage(device)");
	assert.ok(
		opened > watch.indexOf('get(pose$) === "screen"'),
		"and it is opened inside the pose's guard",
	);
	// the subscription's lifetime is still the shell's
	assert.match(shell, /const unwatch = watch_screen\(\);/);
	assert.match(shell, /return \(\) => \{\s*unwatch\(\);/);
});

/**
 * **A wake from home prices no trip** — the owner: *the machine looking really
 * small and bugging out after clicking on a search item and going to kurji to
 * see that item… I end up having to restart the app after that.*
 *
 * A search hit lands on `k/{id}`, and that page's lightbox is a takeover, so
 * the machine owes the screen a berth. The takeover can be up **before the
 * machine's first frame on the new island**: `Details` reads its record through
 * `subscribeTo`'s memoised store (`@stores/socket`), which still carries the
 * last visit's answer, so `media` is set in the island's *first* render and the
 * entry is in `takeovers$` even before `announce` tells the shell which island
 * it is standing in.
 *
 * `p` — the traveler's geometry — is a `$:` statement, and Svelte runs those in
 * a flush of its own. On the frame `reconcile` wakes the machine out of `home`
 * (nothing drawn there, so `p` is null) the traveler is set *inside* the frame
 * while `p` is still home's — so a berth routed from that frame prices a trip
 * against `null`: `pose` → `x_rest(p)` reads `p.tip` and throws. And the throw
 * was the end of the machine then, because `onMount`'s `loop` re-armed its next
 * frame *after* the frame's work: no gear drawing, no berth taken and no
 * corner hitbox came back for the life of the page. That was the restart. The
 * loop now re-arms in a `finally` and says the burn (the cell below), so this
 * guard is the one that keeps a half-priced frame from burning once a frame.
 *
 * The rule is the invariant: a frame is priced only when the gear and its parts
 * are one epoch. The wake's own frame is the wake's alone; the next one has both.
 */
test("a wake from home prices no trip: the gear and its parts are one epoch", () => {
	// scoped to `reconcile`, because `paint` keeps the same guard for the same
	// reason and one of the two is the frame, the other the drawing
	const body = machine.slice(
		machine.indexOf("function reconcile("),
		machine.indexOf("function lead_now(")
	);
	const wake = body.indexOf('if (mode === "home")');
	const guard = body.indexOf("if (!traveler || !p) return;");
	const berth = body.indexOf("if (!same_berth(bt_to, berth))");
	assert.ok(wake > -1 && guard > wake, "the wake is above the guard — it is what sets the half");
	assert.ok(guard > -1 && berth > -1, "`reconcile` holds the gear, its parts, and the berth");
	assert.ok(guard < berth, "…and a frame with no parts never prices a trip");
	// the why, executed rather than asserted twice: the pose machine throws
	// without parts, from the very `x` a fresh schedule leaves null — which is
	// the state a wake sets up (`ch_start`), and the state a berth would price
	assert.equal(start().x, null, "a fresh schedule has no x — the frame a wake is in");
	assert.throws(() => pose(start(), null, KNOBS), /tip/, "a pose with no parts is a throw");
});

/**
 * **A throwing frame is a bad frame, never the end of the clock.** The same
 * owner report as the wake cell above, seen from the other side: `loop` used to
 * re-arm its next rAF *after* the frame's work, so the one `TypeError` the
 * berth router threw (221bec19) ended every drawing, berth and hitbox until a
 * reload. The fix is the loop's, not the guard's — re-arm in `finally`, so the
 * next frame is owed whatever this one did, and say so: a dead machine is
 * worse than a logged burn, an unbounded silent log is worse than both
 * (`slepau/kurji/src/serve.rs::record_sweep_abort`'s rule, on the box side).
 */
test("a throwing frame re-arms in the finally, and the burn is said, throttled, and reset", () => {
	const mount = machine.slice(
		machine.indexOf("onMount(() => {"),
		machine.indexOf("function reconcile("),
	);
	const loop = mount.slice(
		mount.indexOf("let burnt = 0;"),
		mount.indexOf("onDestroy(() => cancelAnimationFrame(raf));"),
	);
	// the re-arm is the finally's: whatever the frame did, the next one is owed
	assert.match(
		loop,
		/try \{[\s\S]*\} finally \{\s*raf = requestAnimationFrame\(loop\);\s*\}/,
		"the frame's work is guarded, and the re-arm is the finally's",
	);
	assert.equal(
		(loop.match(/requestAnimationFrame\(loop\)/g) ?? []).length,
		2,
		"two arms and no third: the finally's, and the mount's first",
	);
	// never silent: the error goes out with its stack, and a burn is throttled
	assert.match(loop, /catch \(e\)/, "a thrown frame is described, never swallowed");
	assert.match(loop, /console\.error\(/, "the first throw is said out loud");
	assert.match(loop, /BURN_QUIET_MS = \d+/, "the quiet interval is a named constant");
	assert.match(loop, /t - said >= BURN_QUIET_MS/, "…and the burn is throttled by it");
	assert.match(loop, /,\s*e,?\s*\)/, "the throw itself (and so its stack) is the line's tail");
	// and a frame that lands closes the burn, so a second one is news again
	assert.match(loop, /burnt = 0/, "a good frame resets the count");
});
