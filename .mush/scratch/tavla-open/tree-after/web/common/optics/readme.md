# Optics

How everything looks at the door, from one folder.

| Path | What |
|------|------|
| `icons/<app>.svg` | The one glyph per app — the favicon, the manifest icon, the launcher tile. Edit these (a rework is planned); everything raster is derived. |
| `styles/` | The shared look: `water.css` (the base theme), `index.css`, `home.scss`, `preload.css` — the `@styles` alias points here. |
| `fonts/` | The webfonts `water.css` loads. |
| `screens/<app>-{narrow,wide}.png` | Store-listing screenshots the webmanifests reference. |
| `gen/` | **Generated** by `optics render` (`scripts/optics.nu`): favicon PNGs, PWA maskables, the webmanifests. Gitignored — run `optics render` once after a fresh clone, before building the web apps. Never hand-edited. |

Pages link the sources through the `@optics` alias (`web/package.json`):

```html
<link rel="icon" type="image/svg+xml" href="npm:@optics/icons/chunk.svg">
<link rel="icon" type="image/png" href="npm:@optics/gen/chunk.png?width=64&height=64">
<link rel="manifest" href="npm:@optics/gen/chunk.webmanifest">
```

The manifest table (names, descriptions, start urls) lives in
`scripts/optics.nu`; the Tauri app icon set (`app/src-tauri/icons`, Android
mipmaps included) is rendered by the same command and gitignored the same
way. Changing a glyph is: edit the svg, `optics render`, commit the svg.

Every rendered asset wears its slepau's colors: the shared palette is one
hue with a small tilt per app (`water.css`'s `--hue: 150` plus the
`--hue-offset` each island/door sets), and `scripts/optics.nu` mirrors those
offsets in its `HUES` table to bake the dark-theme tone-on-ground pair
(`oklch(0.72 0.15 h)` on `oklch(0.23 0.024 h)`) into the favicon PNGs,
maskables, and manifest colors. Login stays achromatic on purpose; the
launcher icon wears talebox's own tilt like everything else (its ground is
mirrored in the Android adaptive-icon color, `res/values/colors.xml`).
Source svgs stay color-agnostic (`fill="currentColor"`/white) — the color
is applied at render time.
