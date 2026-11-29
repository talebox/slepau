#!/bin/nu

# Optics: how everything looks at the door, rendered from one folder.
#
# `web/common/optics` holds the sources — one glyph per app in `icons/`,
# store screenshots in `screens/`, the shared styles in `styles/` — and
# `optics render` bakes everything derived into `optics/gen/`: favicon
# PNGs, PWA maskables, the webmanifests, and the Tauri app icon set.
# The HTML pages link the sources and `gen/` through the `@optics` alias
# (web/package.json), so changing a glyph is: edit the svg, `optics render`,
# commit the svg. Everything rendered is gitignored (`gen/`, app/src-tauri/
# icons, the Android mipmap rasters) — run this once after a fresh clone.
#
# Tools: rsvg-convert + magick (both on the dev box; kurji uses them too).

const OPTICS = "web/common/optics"

# The shared palette is one hue with a small tilt per slepau (water.css's
# `--hue: 150` + `--hue-offset`); the offsets here mirror `@stores/registry`
# (the islands) and each standalone door's scss. `null` is login's: it tilts
# toward no app at all (login/index.scss), so its glyph carries no chroma.
# The corner the app icon wears, as a fraction of its side. Apple's
# continuous corner is ~0.2237, which reads as "rounded" rather than as a
# circle. `app/src-tauri/src/tray/icon.rs` clips the tray's copy to the same
# number at whatever size the status area asks for, so the two agree.
const CORNER = 0.22

const HUE = 150
const HUES = {
	talebox: 0
	auth: 15
	chunk: -15
	kurji: 30
	tavla: 45
	vreji: -30
	rilti: 75
	samn: 60
	zarci: -45
	emojis: 0
	login: null
	play: 0
}


# oklch → #rrggbb. Neither rsvg-convert nor magick parse CSS `oklch()`,
# so water.css's color math is reproduced here (OKLab, Björn Ottosson's
# matrices) to keep the rendered assets on the exact palette the pages use.
def oklch [l: float, c: float, h: float] {
	let hr = $h * 3.141592653589793 / 180
	let a = $c * ($hr | math cos)
	let b = $c * ($hr | math sin)
	let l_ = ($l + 0.3963377774 * $a + 0.2158037573 * $b) ** 3
	let m_ = ($l - 0.1055613458 * $a - 0.0638541728 * $b) ** 3
	let s_ = ($l - 0.0894841775 * $a - 1.2914855480 * $b) ** 3
	[
		(4.0767416621 * $l_ - 3.3077115913 * $m_ + 0.2309699292 * $s_)
		(-1.2684380046 * $l_ + 2.6097574011 * $m_ - 0.3413193965 * $s_)
		(-0.0041960863 * $l_ - 0.7034186147 * $m_ + 1.7076147010 * $s_)
	] | each {|v|
		let v = if $v <= 0.0031308 { $v * 12.92 } else { 1.055 * ($v ** (1.0 / 2.4)) - 0.055 }
		let v = ([([$v 0.0] | math max) 1.0] | math min)
		$v * 255 | math round | into int | format number | get lowerhex
			| str substring 2.. | fill --alignment right --character "0" --width 2
	} | prepend "#" | str join
}

# The dark-theme palette (water.css's) at one slepau's tilt: `ink` is the
# app's tone (--serration), `bg`/`theme` its ground (--background /
# --background-body). A glyph without a row keeps the untilted hue.
def palette [name: string] {
	let off = if $name in $HUES { $HUES | get $name } else { 0 }
	let c = if $off == null { 0.0 } else { 1.0 }
	let h = ($HUE + ($off | default 0)) | into float
	{
		ink: (oklch 0.72 (0.15 * $c) $h)
		bg: (oklch 0.23 (0.024 * $c) $h)
		theme: (oklch 0.27 (0.024 * $c) $h)
	}
}

# One manifest per page, from one table. `icon` names the glyph in
# `optics/icons` (the shell wears talebox's); `screens` says whether
# `optics/screens/<app>-{narrow,wide}.png` exist for the store listing.
const MANIFESTS = [
	[app icon name desc start screens];
	[talebox talebox "Talebox" "Your boxes, your data, your story." "/" false]
	[shell talebox "Talebox" "Your boxes, your data, your story." "/app" false]
	[auth auth "Auth" "A user management utility for admins." "/app" true]
	[chunk chunk "Chunk" "A chunking based notes app." "/app" true]
	[kurji kurji "Kurji" "Your records, and the views you see them in." "/app" true]
	[samn samn "Samn" "A smart arduino mesh network." "/app" false]
	[zarci zarci "Zarci" "A store." "/" false]
	[emojis emojis "Emojis" "Local emoji search." "/" false]
	[login login "Login" "The door in." "/login" false]
	[play play "Play" "The motion playground." "/play" false]
]

# One glyph, rasterized. A stylesheet rather than editing the svg: CSS wins
# over presentation attributes, so one rule recolors every source no matter
# whether it says `fill="white"`, `fill="currentColor"`, or nothing at all.
def glyph [svg: string, out: string, size: int, fill: string] {
	mkdir .tmp/optics
	$"svg { fill: ($fill); color: ($fill); }" | save -f .tmp/optics/fill.css
	(rsvg-convert --stylesheet .tmp/optics/fill.css
		-w $size -h $size --keep-aspect-ratio
		$svg -o $out)
}

# A glyph centered on a solid square — the shape PWA maskables and the
# launcher tile want. `scale` keeps it inside the platform's safe zone.
def tile [svg: string, out: string, size: int, fill: string, bg: string, scale: float] {
	let inner = ($size * $scale | into int)
	glyph $svg .tmp/optics/glyph.png $inner $fill
	(magick -size $"($size)x($size)" $"canvas:($bg)"
		.tmp/optics/glyph.png -gravity center -composite
		-define png:exclude-chunks=date,time $out)
}

# Takes a square tile's corners off, in place.
#
# Only the app icon wants this. A PWA maskable is cropped by the platform
# and has to stay full-bleed — rounding one puts gaps where the crop
# expects paint — and a bare glyph has no ground to round in the first
# place. Antialiased, because a jagged corner in a launcher reads as a
# broken icon.
def round_off [file: string, size: int] {
	let r = ($size * $CORNER | math round | into int)
	let edge = ($size - 1)
	(magick -size $"($size)x($size)" canvas:black
		-fill white -draw $"roundrectangle 0,0,($edge),($edge),($r),($r)"
		.tmp/optics/corner.png)
	(magick $file .tmp/optics/corner.png
		-alpha off -compose CopyOpacity -composite
		-define png:exclude-chunks=date,time .tmp/optics/rounded.png)
	mv -f .tmp/optics/rounded.png $file
}

# The house's own word, as a raster: `optics/fonts/OpenSans.woff2` (water.css's
# leading family) decompressed to a ttf ImageMagick can read. librsvg takes its
# text from fontconfig and ignores `@font-face`, so the banner's name is drawn
# by magick and never through the stylesheet — the glyph still is.
#
# `woff2_decompress` is the woff2 package's own tool (it comes with the fonts
# it converts). A box without it is told once, and the name falls back to the
# first sans fontconfig answers with rather than failing the whole render: a
# banner in the wrong face is still a banner, and no APK should fail to build
# over a font. Installed on the dev box — see "Tools" above.
def house_font []: nothing -> string {
	let woff = $"($OPTICS)/fonts/OpenSans.woff2"
	let ttf = ".tmp/optics/OpenSans.ttf"
	if ($ttf | path exists) { return $ttf }
	# **The scratch dir is this function's to make, not its caller's**: `tv_banner`
	# asks for the face *before* it makes `.tmp/optics`, so a box that has never
	# rendered (a fresh worktree, a cleaned `.tmp`) failed at the `cp` below and
	# took the whole render — and with it the APK's banner — down with it.
	mkdir .tmp/optics
	if not ($woff | path exists) {
		print $"($woff) is missing; the banner's name wears the system sans."
		return "DejaVu-Sans"
	}
	if (which woff2_decompress | is-empty) {
		print "woff2_decompress isn't installed; the banner's name wears the system sans."
		return "DejaVu-Sans"
	}
	cp $woff .tmp/optics/
	^woff2_decompress .tmp/optics/OpenSans.woff2
	$ttf
}

# The Android TV banner: `res/drawable-xhdpi/banner.png`, 320x180 — the size
# Android TV's home row asks a tv-compatible app for (160x90dp at xhdpi), which
# is why it is xhdpi and not another density. The app's own glyph and its name
# on the house's ground (`palette`'s bg/ink, the same pair the launcher tile
# wears), rasterized here for the same reason as every other icon: a committed
# PNG is a decision nobody can re-run, and this one must change with the glyph.
#
# The manifest points at it (`android:banner="@drawable/banner"`), so the path
# and the resource name are one fact: rename either and the TV row goes blank.
def tv_banner [svg: string, name: string, out: string] {
	let p = (palette "talebox")
	let font = (house_font)
	mkdir .tmp/optics
	# the mark, at a third of the banner's height with room to breathe
	glyph $svg .tmp/optics/banner-glyph.png 88 $p.ink
	# the name, at ten-foot size: the stroke is a half pixel, which is what makes
	# a regular-weight face read as a title from across a room (a variable
	# font's wght axis is not reachable from magick, and a synthesized bold is a
	# smear — worse than a hair of stroke)
	^magick -background none -fill $p.ink -stroke $p.ink -strokewidth 0.5 -font $font -pointsize 42 $"label:($name)" .tmp/optics/banner-name.png
	# glyph at the left, name beside it, both on the optical centre line
	^magick -size 320x180 $"canvas:($p.bg)" .tmp/optics/banner-glyph.png -gravity West -geometry +28+1 -composite .tmp/optics/banner-name.png -gravity West -geometry +128+0 -composite -depth 8 -define png:exclude-chunks=date,time $out
}

# The webmanifest a page links, `gen/`-relative: the icons sit beside it,
# the screenshots one folder up. Parcel's webmanifest transformer resolves
# (and hashes) every src, so the `?width`/`?as` queries do the resizing.
def manifest [row: record] {
	let icons = [
		{
			src: $"($row.icon).png?width=256&height=256"
			sizes: "256x256"
			type: "image/png"
			purpose: "any"
		}
		{
			src: $"($row.icon)-maskable.png"
			sizes: "512x512"
			type: "image/png"
			purpose: "any maskable"
		}
	]
	let screens = if $row.screens {
		[
			{
				src: $"../screens/($row.app)-narrow.png?as=jpeg"
				sizes: "1125x2436"
				type: "image/jpeg"
				form_factor: "narrow"
			}
			{
				src: $"../screens/($row.app)-wide.png?as=jpeg"
				sizes: "2160x1620"
				type: "image/jpeg"
				form_factor: "wide"
			}
		]
	} else { [] }
	{
		name: $row.name
		short_name: $row.name
		description: $row.desc
		icons: $icons
		screenshots: $screens
		start_url: $row.start
		scope: $row.start
		display: "standalone"
		orientation: "any"
		background_color: (palette $row.icon).bg
		theme_color: (palette $row.icon).theme
		dir: "auto"
		lang: "en"
		categories: ["productivity" "utilities"]
	}
}

# Renders everything derived from the optics sources: `gen/` (favicon PNGs,
# maskables, webmanifests) and the Tauri app icon set. Idempotent; run it
# after touching any svg or the table above, and commit what changed.
export def "optics render" [] {
	mkdir $"($OPTICS)/gen"

	# Every glyph: a 256 favicon PNG (Safari and the manifests; the pages
	# link the svg itself first) and a 512 maskable tile — each in its own
	# slepau's colors: the app's tone on the app's ground.
	let glyphs = (ls $"($OPTICS)/icons/*.svg")
	for f in $glyphs {
		let name = ($f.name | path parse | get stem)
		let p = (palette $name)
		glyph $f.name $"($OPTICS)/gen/($name).png" 256 $p.ink
		tile $f.name $"($OPTICS)/gen/($name)-maskable.png" 512 $p.ink $p.bg 0.56
	}

	# The manifests, one per page in the table
	for row in $MANIFESTS {
		manifest $row | to json --indent 1 | save -f $"($OPTICS)/gen/($row.app).webmanifest"
	}

	# The app icon: the talebox glyph on its own hue, same palette as the
	# maskables. `cargo tauri icon` fans it out into every platform size
	# (incl. the Android mipmaps), so the phone never ships the stock
	# placeholder again. Keep `ic_launcher_background` (Android's adaptive
	# icon color, res/values/colors.xml) in step with this tile's ground.
	let p = (palette "talebox")
	mkdir app/src-tauri/icons
	tile $"($OPTICS)/icons/talebox.svg" app/src-tauri/icons/icon.png 1024 $p.ink $p.bg 0.62
	# Rounded here, before the fan-out, so every platform's copy inherits one
	# decision: the launcher png `release.nu` stages, the .ico, the .icns, the
	# window icon, and the tray's source. The two platforms that mask icons
	# themselves come out unchanged, which is what we want — Android's
	# adaptive crop is harder than this and the corners it reveals are
	# `ic_launcher_background`, this same ground; iOS gets `--ios-color`
	# below for the same reason.
	round_off app/src-tauri/icons/icon.png 1024

	# The Android TV banner, from the same mark: gitignored like the launcher
	# rasters beside it (app/.gitignore), and the manifest's `android:banner`
	# points at the resource name this line always writes.
	mkdir app/src-tauri/gen/android/app/src/main/res/drawable-xhdpi
	tv_banner $"($OPTICS)/icons/talebox.svg" "Talebox" app/src-tauri/gen/android/app/src/main/res/drawable-xhdpi/banner.png

	if (which cargo-tauri | is-not-empty) {
		cd app/src-tauri
		# `--ios-color` is not cosmetic: the App Store refuses an icon with an
		# alpha channel, so the CLI flattens the iOS set — onto **white** by
		# default, which with a rounded source is four white corners. iOS's
		# own mask is a superellipse, fuller at the diagonal than our circle,
		# so it would show them. Flattened onto the tile's ground instead:
		# opaque, store-legal, invisible under the mask.
		cargo tauri icon icons/icon.png --ios-color $p.bg
	} else {
		print $"cargo-tauri isn't installed; app/src-tauri/icons/icon.png is fresh, run `cargo tauri icon icons/icon.png --ios-color ($p.bg)` in app/src-tauri to fan it out."
	}

	print $"optics rendered: ($glyphs | length) glyphs, ($MANIFESTS | length) manifests, the app icon, and the TV banner."
}
