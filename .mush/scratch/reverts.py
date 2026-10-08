#!/usr/bin/env python3
"""Revert proofs: break one rule at a time, run its cell, print the red, restore.

Each case is (name, file, test, old, new): the exact source text `old` is
swapped for `new`, the named cell file is run from `web/`, the failing lines
are printed, and the file is restored. Run from the workspace root.
"""
import subprocess
import sys
from pathlib import Path

ROOT = Path.cwd()
WEB = ROOT / "web"

SIZES = "web/apps/tavla/lib/sizes.js"
KINDS = "web/apps/tavla/lib/kinds.js"
CHART = "web/apps/tavla/lib/chart_shape.js"
INLINE = "web/apps/tavla/lib/inline_sizes.js"
BAND = "web/apps/tavla/MediaBand.svelte"

CASES = [
    (
        "the reserve style from a known shape",
        SIZES,
        "apps/tavla/sizes.test.js",
        "\treturn `width: ${w}px; aspect-ratio: auto ${w} / ${h}`",
        '\treturn ""',
    ),
    (
        "the fallback when nothing is known",
        SIZES,
        "apps/tavla/sizes.test.js",
        '\t\treturn ""\n\tconst w = Math.round(size.w)\n\tconst h = Math.round(size.h)\n\treturn `width: ${w}px; aspect-ratio: auto ${w} / ${h}`',
        '\t\treturn "width: 0px"\n\tconst w = Math.round(size.w)\n\tconst h = Math.round(size.h)\n\treturn `width: ${w}px; aspect-ratio: auto ${w} / ${h}`',
    ),
    (
        "the cache stays in its budget, oldest first",
        SIZES,
        "apps/tavla/sizes.test.js",
        "\t\tif (used + cost > budget) continue",
        "\t\tif (false) continue",
    ),
    (
        "the box's own answer beats the device's memory",
        KINDS,
        "apps/tavla/kinds.test.js",
        "\tif (!known || known.failed) return null",
        "\tif (!known) return null",
    ),
    (
        "the HEAD reads the shape headers",
        KINDS,
        "apps/tavla/kinds.test.js",
        '\t\tw: Number(res.headers.get("x-media-width")) || undefined,\n\t\th: Number(res.headers.get("x-media-height")) || undefined,\n',
        "",
    ),
    (
        "a record is asked once, however many messages carry it",
        KINDS,
        "apps/tavla/kinds.test.js",
        "\t\tasked.add(id)",
        "\t\t// asked.add(id)",
    ),
    (
        "a chart's own viewBox is its shape, never a guess",
        CHART,
        "apps/tavla/chart_shape.test.js",
        'export function shape_of_svg(text) {\n\tconst box = attr(text, "viewBox")',
        'export function shape_of_svg(text) {\n\treturn { w: 16, h: 9 }\n\tconst box = attr(text, "viewBox")',
    ),
    (
        "the ratio alone, where the sheet owns the width",
        SIZES,
        "apps/tavla/sizes.test.js",
        "\treturn `aspect-ratio: auto ${w} / ${h}`",
        "\treturn `width: ${w}px; aspect-ratio: auto ${w} / ${h}`",
    ),
    (
        "the band reserves from the box's answer, memory behind it",
        BAND,
        "apps/tavla/sizes.test.js",
        "\t\t\t\t: reserve_style(dims_of(known(file)) ?? size_of(file.id)),",
        "\t\t\t\t: reserve_style(size_of(file.id)),",
    ),
    (
        "her words reserve from the box's answer, memory behind it",
        INLINE,
        "apps/tavla/sizes.test.js",
        "style_for(dims_of(get(kinds.kinds$)[id]) ?? size_of(id), width)",
        "style_for(size_of(id), width)",
    ),
]


def run(case):
    name, rel, test, old, new = case
    path = ROOT / rel
    text = path.read_text()
    assert old in text, f"{rel}: the text to break was not found ({name})"
    path.write_text(text.replace(old, new, 1))
    try:
        r = subprocess.run(
            ["node", "--test", test],
            cwd=WEB,
            capture_output=True,
            text=True,
        )
        lines = r.stdout.splitlines()
        bad = [i for i, l in enumerate(lines) if l.startswith("not ok")]
        print(f"=== {name} ({rel}) -> {'RED' if bad else 'GREEN (no proof!)'}")
        for i in bad:
            for l in lines[i : i + 7]:
                print("   ", l)
        if not bad:
            print("    exit", r.returncode)
    finally:
        path.write_text(text)


for case in CASES:
    run(case)
print("restored every file")
