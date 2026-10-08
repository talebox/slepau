#!/usr/bin/env python3
"""Merge MediaList.svelte into MediaPicker.svelte: with `Modal full` (the shared
pose the emoji picker landed), the surface and the sheet are one file — the
same shape as `common/comps/Emojis.svelte`. Run from the workspace root."""
from pathlib import Path

root = Path(__file__).resolve().parents[3]
src = root / "web/apps/chunk/comps/MediaList.svelte"
dst = root / "web/apps/chunk/comps/MediaPicker.svelte"
text = src.read_text()

HEAD = '''<script>
	/**
	 * **The media picker** — the component `Edit.svelte` mounts, and the whole
	 * of it: the surface, the listing, the selection and the two roads into a
	 * note. It replaced the pair of fixed `div`s that used to live inline in
	 * the editor (and `common/comps/AllSelectable.svelte`, a chunky *shared*
	 * component gluing another island's store and its 975-line `Media.svelte`
	 * into a bespoke listing whose cursor splices sat inline in a reactive
	 * block, untestable and reachable from nowhere but chunk).
	 *
	 * **One component, two poses, and the pointer picks** (`apps/tavla/lib/env.js`:
	 * touch decides the shape, width decides nothing): on a phone it *is* the
	 * screen — `Modal`'s `full`, full bleed with no backdrop, the way tavla's
	 * drawer takes the list — and on a desk a centred plate. `Modal` owns the
	 * dialog's machinery (Escape, the focus trap, the element focus returns
	 * to) and the `Takeover` inside it owns the gear's berth; this file owns
	 * only the sheet, insets and action row included. `Emojis.svelte` is the
	 * precedent, and the sibling picker.
	 *
	 * **One listing, two questions.** A library's own page — `views/{id}/paged`,
	 * kurji's one listing door (`slepau/kurji/src/socket.rs`) — and the box's
	 * own name search over it are the *same* ask with a `search` on it, so
	 * they are one list: the field's words change what the next ask asks, and
	 * the answer replaces what was there (`picker.js::land`). The id is the
	 * home view's, or whichever of the person's own saved views the row under
	 * the field is on — a view *is* this house's album (`docs/room.md`), so
	 * the picker browses the person's questions instead of minting a shelf.
	 * Nothing is filtered here: the door greps the names itself
	 * (`picker.js`'s head says which rule that is, and what is owed).
	 *
	 * **A tile is the library's own record drawer**, asked the cell's own box:
	 * `Media.svelte` in `grid` mode — the room field's own idiom — draws the
	 * pre-warmed poster, a video's play mark, an audio waveform, a document's
	 * first page, and the family's card for a kind nothing can picture. Under
	 * it stands the record's own family mark (`file_icons.js`), so a tile the
	 * box cannot serve is never a hole. The cells are **squares the grid
	 * owns** (a fixed track, `aspect-ratio: 1`), so every box is reserved
	 * before its bytes and a picture landing can move nothing.
	 *
	 * The rules are `./picker.js` — pure, `picker.test.js`'s cells — and this
	 * file is only what to paint.
	 */
	import Modal from "@comps/Modal.svelte";
'''

text = text.replace(
    text[: text.index('\timport { onDestroy, onMount } from "svelte";')], HEAD, 1
)

reps = [
    (
        '\t/** A coarse pointer: the surface is the screen, so the sheet fills it and\n\t *  no field takes the caret on its own (`MediaPicker.svelte` owns the\n\t *  pose; this is its other half). */\n\texport let phone = false;\n\n',
        '\t/** The pose\'s own question in JS, where CSS cannot ask it: **does a\n\t *  thumb land here** — `(pointer: coarse)`, `Modal`\'s `full` axis and the\n\t *  one `Emojis.svelte` reads. It decides one thing only: whether the field\n\t *  takes the caret on open. */\n\tconst coarse = () => globalThis.matchMedia?.("(pointer: coarse)")?.matches ?? false;\n\n',
    ),
    (
        "\tonMount(() => {\n\t\tif (!phone) find?.focus();\n\t});",
        "\tonMount(() => {\n\t\tif (!coarse()) find?.focus();\n\t});",
    ),
    ('<div class="picker" class:phone>', '<Modal {on_close} full>\n\t<div class="picker">'),
    ("\t</footer>\n</div>\n\n<style>", "\t</footer>\n\t</div>\n</Modal>\n\n<style>"),
    (
        "\t.picker.phone .tiles {\n\t\tmax-height: none;\n\t}",
        "\t/* A phone's own insets, and the grid takes what is left of the screen: the\n\t   sheet *is* the screen there (`Modal`'s `full`, which pads nothing), so the\n\t   notch and the gesture bar are its edges. */\n\t@media (pointer: coarse) {\n\t\t.picker {\n\t\t\tpadding: calc(env(safe-area-inset-top, 0px) + 0.5rem) 0.5rem\n\t\t\t\tcalc(env(safe-area-inset-bottom, 0px) + 0.5rem);\n\t\t}\n\t\t.tiles {\n\t\t\tmax-height: none;\n\t\t}\n\t}",
    ),
    (
        "\t/* The action row's own left half is bare on purpose: a surface that owns the\n\t   screen names one corner for the machine's berth, and this is it\n\t   (`MediaPicker.svelte`'s `Takeover`). The count and the door's own\n\t   sentence sit *by the buttons*, where a hand is. */",
        "\t/* The action row's own left half is bare on purpose: the machine's berth on\n\t   a phone's own screen is the bottom border, centred (`Modal`'s\n\t   `Takeover`), and this row keeps out of its way. The count and the door's\n\t   own sentence sit *by the buttons*, where a hand is. */",
    ),
]

for old, new in reps:
    assert old in text, old[:70]
    text = text.replace(old, new, 1)

dst.write_text(text)
src.unlink()
print("wrote", dst, len(text.splitlines()), "lines; removed", src.name)
