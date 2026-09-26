//! The tray icon: the app's own square, resampled small and with the
//! corners taken off.
//!
//! The *look* of everything else is rendered once by `optics render`
//! (scripts/optics.nu) and committed as an asset. This one can't be: a tray
//! icon is wanted at whatever height the status area happens to be, and a
//! corner radius that was right at 512px is a smudge at 22. So the rounding
//! happens here, at the size actually asked for, over the same
//! `icons/icon.png` optics already made — one source, sharp at every size.

use tauri::image::Image;

/// How much of the icon's side each corner eats. Apple's continuous corner
/// is ~0.2237 of the side, which reads as "rounded" rather than as a
/// circle; 0.5 here would be a circle, if that is ever what's wanted.
const CORNER: f32 = 0.22;

/// The window icon at `size`×`size`, corners rounded.
///
/// Straight (non-premultiplied) RGBA, which is what `tauri::image::Image`
/// holds and what [`super::native`] hands back to Tauri. [`super::sni`]
/// premultiplies on its way to the wire, where the receiver is cairo.
pub fn rounded(src: &Image<'_>, size: u32) -> Vec<u8> {
	let mut rgba = resample(src.rgba(), src.width(), src.height(), size);
	round_off(&mut rgba, size);
	rgba
}

/// Box-average down to `size`, which is the right filter for the reduction
/// this actually is (512 → 22 or so): every source pixel lands in exactly
/// one destination pixel and none is skipped, which is what keeps a thin
/// glyph from disappearing between samples the way nearest-neighbour lets
/// it. Colours are averaged weighted by alpha, so fully transparent pixels
/// can't tint their neighbours.
fn resample(rgba: &[u8], w: u32, h: u32, size: u32) -> Vec<u8> {
	let mut out = vec![0u8; (size as usize) * (size as usize) * 4];
	if w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
		return out;
	}
	for y in 0..size {
		// The half-open band of source rows this destination row stands
		// for; at least one row even when scaling up.
		let y0 = y * h / size;
		let y1 = ((y + 1) * h / size).max(y0 + 1).min(h);
		for x in 0..size {
			let x0 = x * w / size;
			let x1 = ((x + 1) * w / size).max(x0 + 1).min(w);

			let (mut r, mut g, mut b, mut a) = (0f32, 0f32, 0f32, 0f32);
			let mut n = 0f32;
			for sy in y0..y1 {
				for sx in x0..x1 {
					let i = ((sy as usize) * (w as usize) + sx as usize) * 4;
					let pa = rgba[i + 3] as f32 / 255.0;
					r += rgba[i] as f32 * pa;
					g += rgba[i + 1] as f32 * pa;
					b += rgba[i + 2] as f32 * pa;
					a += pa;
					n += 1.0;
				}
			}

			let o = ((y as usize) * (size as usize) + x as usize) * 4;
			// Back out of the alpha weighting: `a` is the summed coverage,
			// so dividing by it gives the colour as if it were all opaque.
			if a > 0.0 {
				out[o] = (r / a).round().clamp(0.0, 255.0) as u8;
				out[o + 1] = (g / a).round().clamp(0.0, 255.0) as u8;
				out[o + 2] = (b / a).round().clamp(0.0, 255.0) as u8;
			}
			out[o + 3] = (a / n * 255.0).round().clamp(0.0, 255.0) as u8;
		}
	}
	out
}

/// Clip the alpha channel to a rounded square's coverage.
///
/// The distance to a rounded box is the distance to the inner rectangle its
/// corner circles ride on, less the radius — negative inside, positive out.
/// Turning that into coverage over one pixel is the anti-aliasing, and it
/// is the whole reason this isn't a hard mask: at 22px a jagged corner
/// looks like a rendering bug, which is what we were trying to stop showing
/// people in the first place.
///
/// `min` and not a multiply, because the source arrives already rounded —
/// `optics render` takes the same corner off `icons/icon.png` so that the
/// launcher, the .ico and the .icns all wear it too. Multiplying two
/// overlapping anti-aliased edges would eat a sliver of the corner on every
/// pass; clipping to a shape is idempotent, which is what this means.
fn round_off(rgba: &mut [u8], size: u32) {
	let half = size as f32 / 2.0;
	let radius = (size as f32 * CORNER).max(1.0);
	let flat = half - radius;
	for y in 0..size {
		for x in 0..size {
			let dx = ((x as f32 + 0.5) - half).abs() - flat;
			let dy = ((y as f32 + 0.5) - half).abs() - flat;
			let d = if dx > 0.0 && dy > 0.0 {
				dx.hypot(dy) - radius
			} else {
				dx.max(dy) - radius
			};
			let cover = (0.5 - d).clamp(0.0, 1.0);
			let i = (((y as usize) * (size as usize) + x as usize) * 4) + 3;
			rgba[i] = rgba[i].min((cover * 255.0).round() as u8);
		}
	}
}

#[cfg(test)]
mod tests {
	use tauri::image::Image;

	use super::{CORNER, resample, rounded};

	/// A solid opaque square, the shape the real icon is.
	fn solid(size: u32) -> Image<'static> {
		Image::new_owned(vec![255; (size as usize) * (size as usize) * 4], size, size)
	}

	fn alpha(rgba: &[u8], size: u32, x: u32, y: u32) -> u8 {
		rgba[(((y as usize) * (size as usize) + x as usize) * 4) + 3]
	}

	#[test]
	fn the_corners_come_off_and_the_middle_stays() {
		let size = 64;
		let out = rounded(&solid(256), size);
		assert_eq!(out.len(), (size as usize) * (size as usize) * 4);

		// The very corner is outside every rounded square worth the name.
		assert_eq!(alpha(&out, size, 0, 0), 0, "top-left corner");
		assert_eq!(alpha(&out, size, size - 1, 0), 0, "top-right corner");
		assert_eq!(alpha(&out, size, 0, size - 1), 0, "bottom-left corner");
		assert_eq!(alpha(&out, size, size - 1, size - 1), 0, "bottom-right");

		// The middle is untouched, and so is the middle of each flat edge —
		// rounding the corners must not shave the sides.
		let mid = size / 2;
		assert_eq!(alpha(&out, size, mid, mid), 255, "middle");
		assert_eq!(alpha(&out, size, mid, 0), 255, "top edge");
		assert_eq!(alpha(&out, size, 0, mid), 255, "left edge");
	}

	#[test]
	fn the_corner_is_a_curve_and_not_a_step() {
		// Somewhere along each corner there has to be a partly covered
		// pixel; a hard mask would jag, and at tray sizes that reads as a
		// broken icon.
		let size = 64;
		let out = rounded(&solid(256), size);
		let edge = (0..size)
			.flat_map(|y| (0..size).map(move |x| (x, y)))
			.any(|(x, y)| matches!(alpha(&out, size, x, y), 1..=254));
		assert!(edge, "no anti-aliased pixel anywhere on the corners");
	}

	#[test]
	fn the_radius_is_a_radius() {
		// A pixel just inside the corner arc is covered, one just outside
		// is not — i.e. the curve sits where CORNER says it does.
		let size = 100;
		let out = rounded(&solid(200), size);
		let r = (size as f32 * CORNER) as u32;
		assert_eq!(alpha(&out, size, r, r), 255, "inside the arc");
		assert_eq!(alpha(&out, size, 1, 1), 0, "outside the arc");
	}

	#[test]
	fn rounding_what_is_already_round_changes_nothing() {
		// The app icon is rounded by `optics render` before it is ever
		// embedded, so this usually masks a shape that already fits. Clipping
		// has to be idempotent — a multiply would eat a sliver of the corner
		// every time, and "every time" is once per size, per launch.
		let size = 64;
		let once = rounded(&solid(256), size);
		let twice = rounded(&Image::new_owned(once.clone(), size, size), size);
		let shape = |px: &[u8]| {
			px.as_chunks::<4>()
				.0
				.iter()
				.map(|p| p[3])
				.collect::<Vec<_>>()
		};
		assert_eq!(
			shape(&once),
			shape(&twice),
			"the corner eroded on a second pass"
		);
	}

	#[test]
	fn resampling_keeps_the_colour_and_the_size() {
		// Two solid halves: whatever the filter does, it must not invent a
		// colour that was never in the source.
		let (w, h) = (8u32, 8u32);
		let mut src = vec![0u8; (w as usize) * (h as usize) * 4];
		for (i, px) in src.as_chunks_mut::<4>().0.iter_mut().enumerate() {
			let left = (i as u32 % w) < w / 2;
			px.copy_from_slice(&[if left { 200 } else { 40 }, 0, 0, 255]);
		}
		let out = resample(&src, w, h, 4);
		assert_eq!(out.len(), 4 * 4 * 4);
		assert_eq!(out[0], 200, "left half stays light");
		assert_eq!(out[3 * 4], 40, "right half stays dark");
		assert!(
			out.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
			"opaque throughout"
		);
	}

	#[test]
	fn a_transparent_source_cant_tint_what_survives() {
		// Half opaque red, half fully transparent white. The transparent
		// side must contribute no colour at all to the blend.
		let (w, h) = (2u32, 1u32);
		let src = vec![255, 0, 0, 255, 255, 255, 255, 0];
		let out = resample(&src, w, h, 1);
		assert_eq!(
			&out[0..3],
			&[255, 0, 0],
			"colour comes from the opaque half"
		);
		assert_eq!(out[3], 128, "…at half coverage");
	}
}
