//! Chart generation tool built on `charts-rs` (ECharts-style themes,
//! native SVG output, PNG via resvg).
//!
//! LLM-friendly by design: accepts several lenient data shapes, keeps the
//! label order the model sent (serde_json `preserve_order`), and returns
//! actionable error messages with examples.

use std::{fs, path::Path};

use charts_rs::{
	BarChart, HorizontalBarChart, LineChart, PieChart, ScatterChart, Series,
	svg_to_png_with_size,
};
use rand::RngExt;
use serde_json::{Value, json};

use crate::{
	config::data_dir, conversation::u32_to_proquint, engine::context::ToolContext,
};

const THEMES: &[&str] = &[
	"grafana", "light", "dark", "ant", "vintage", "walden", "westeros", "chalk", "shine",
	"shadcn",
];
const DEFAULT_THEME: &str = "grafana";
const DATA_SHAPES_HINT: &str = "Use {\"Mon\": 5, \"Tue\": 7}, multi-series {\"A\": {\"Mon\": 1}, \"B\": {\"Mon\": 2}}, {\"labels\": [...], \"values\": [...]}, a number array, or [[x,y], ...] pairs (scatter).";

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "gen_chart",
			"description": "Render a beautiful themed chart; returns a URL to embed in markdown with ![title](url). Default SVG adapts to the viewer's light/dark theme and renders emoji; use png only when a raster export is explicitly needed (emoji won't render there).",
			"parameters": {
				"type": "object",
				"properties": {
					"data": {
						"type": "object",
						"description": "Label->number map (order is kept): {\"Mon\": 5, \"Tue\": 7}. Multi-series: {\"series A\": {\"Mon\": 1, ...}, \"series B\": {...}}. Also accepts {\"labels\": [...], \"values\": [...]}, a plain number array, and for scatter: [[x,y], ...] or {\"series A\": [[x,y], ...]}."
					},
					"kind": {
						"type": "string",
						"enum": ["line", "area", "bar", "horizontal_bar", "pie", "scatter"],
						"default": "line",
						"description": "area = smooth line with filled area"
					},
					"title": { "type": "string", "default": "" },
					"xlabel": { "type": "string", "default": "" },
					"ylabel": { "type": "string", "default": "" },
					"theme": { "type": "string", "enum": THEMES, "default": DEFAULT_THEME },
					"format": { "type": "string", "enum": ["svg", "png"], "default": "svg" },
					"width": { "type": "integer", "default": 800, "minimum": 320, "maximum": 2000 },
					"height": { "type": "integer", "default": 480, "minimum": 240, "maximum": 1600 }
				},
				"required": ["data"]
			}
		}
	})
}

/// Options shared by all chart kinds.
struct ChartOpts {
	title: String,
	subtitle: String,
	theme: String,
	width: f32,
	height: f32,
}

pub fn run(args: Value, _ctx: &ToolContext) -> Value {
	let data = match args.get("data") {
		Some(d) => d.clone(),
		None => {
			return json!({"error": format!("Missing 'data'. {}", DATA_SHAPES_HINT)});
		},
	};
	let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("line");
	let title = args
		.get("title")
		.and_then(|v| v.as_str())
		.unwrap_or("")
		.to_string();
	let xlabel = args.get("xlabel").and_then(|v| v.as_str()).unwrap_or("");
	let ylabel = args.get("ylabel").and_then(|v| v.as_str()).unwrap_or("");
	let theme = args
		.get("theme")
		.and_then(|v| v.as_str())
		.filter(|t| THEMES.contains(t))
		.unwrap_or(DEFAULT_THEME)
		.to_string();
	let format = args.get("format").and_then(|v| v.as_str()).unwrap_or("svg");
	let width = args
		.get("width")
		.and_then(|v| v.as_f64())
		.unwrap_or(800.0)
		.clamp(320.0, 2000.0) as f32;
	let height = args
		.get("height")
		.and_then(|v| v.as_f64())
		.unwrap_or(480.0)
		.clamp(240.0, 1600.0) as f32;

	// Axis labels have no dedicated slot in charts-rs; surface them in the
	// subtitle so the information isn't silently dropped.
	let subtitle = match (xlabel.is_empty(), ylabel.is_empty()) {
		(false, false) => format!("{} by {}", ylabel, xlabel),
		(false, true) => format!("x: {}", xlabel),
		(true, false) => format!("y: {}", ylabel),
		(true, true) => String::new(),
	};

	let opts = ChartOpts {
		title,
		subtitle,
		theme,
		width,
		height,
	};

	let svg = match render_svg(&data, kind, &opts) {
		Ok(svg) => svg,
		Err(e) => return json!({"error": e}),
	};

	write_chart(&svg, format, kind, &opts)
}

/// Apply shared options to any charts-rs chart struct (they share common
/// fields via the derive macro but no common trait).
macro_rules! apply_opts {
	($chart:expr, $opts:expr) => {{
		$chart.width = $opts.width;
		$chart.height = $opts.height;
		$chart.title_text = $opts.title.clone();
		$chart.sub_title_text = $opts.subtitle.clone();
		$chart.margin.right = 20.0;
		// Keep the legend below the title/subtitle block instead of on top of it
		if !$opts.title.is_empty() {
			$chart.legend_margin = Some(charts_rs::Box {
				top: $chart.title_height + $chart.sub_title_height,
				bottom: 5.0,
				..Default::default()
			});
		}
	}};
}

/// A lone series that never got a name has nothing a legend could say. A
/// macro for the same reason as `apply_opts!` — and the read comes before
/// the write, since charts-rs reaches both fields through one `Deref`.
macro_rules! hide_default_legend {
	($chart:expr) => {
		if $chart.series_list.len() == 1 && $chart.series_list[0].name == DEFAULT_SERIES_NAME
		{
			$chart.legend_show = Some(false);
		}
	};
}

fn render_svg(data: &Value, kind: &str, opts: &ChartOpts) -> Result<String, String> {
	match kind {
		"line" | "area" => {
			let (categories, series_list) = cartesian_series(data)?;
			let mut chart = LineChart::new_with_theme(series_list, categories, &opts.theme);
			apply_opts!(chart, opts);
			hide_default_legend!(chart);
			if kind == "area" {
				chart.series_smooth = true;
				chart.series_fill = true;
			}
			chart.svg().map_err(|e| e.to_string())
		},
		"bar" => {
			let (categories, series_list) = cartesian_series(data)?;
			let mut chart = BarChart::new_with_theme(series_list, categories, &opts.theme);
			apply_opts!(chart, opts);
			hide_default_legend!(chart);
			// Value labels on bars read well for small single-series charts
			if chart.series_list.len() == 1 && chart.series_list[0].data.len() <= 12 {
				chart.series_list[0].label_show = true;
			}
			chart.svg().map_err(|e| e.to_string())
		},
		"horizontal_bar" => {
			let (categories, series_list) = cartesian_series(data)?;
			let mut chart =
				HorizontalBarChart::new_with_theme(series_list, categories, &opts.theme);
			apply_opts!(chart, opts);
			hide_default_legend!(chart);
			chart.svg().map_err(|e| e.to_string())
		},
		"pie" => {
			let (categories, series_list) = cartesian_series(data)?;
			// A pie slice per (label, value) of the first series.
			let series = series_list
				.first()
				.ok_or_else(|| format!("Empty data. {}", DATA_SHAPES_HINT))?;
			let slices: Vec<Series> = categories
				.iter()
				.zip(series.data.iter())
				.filter_map(|(label, v)| v.map(|v| Series::new(label.clone(), vec![v])))
				.collect();
			if slices.is_empty() {
				return Err(format!(
					"No numeric values for pie chart. {}",
					DATA_SHAPES_HINT
				));
			}
			let mut chart = PieChart::new_with_theme(slices, &opts.theme);
			apply_opts!(chart, opts);
			// Classic pie (angle = share), not the default nightingale rose
			chart.rose_type = Some(false);
			chart.series_label_formatter = "{a}: {d}".to_string();
			chart.svg().map_err(|e| e.to_string())
		},
		"scatter" => {
			let series_list = scatter_series(data)?;
			let mut chart = ScatterChart::new_with_theme(series_list, &opts.theme);
			apply_opts!(chart, opts);
			hide_default_legend!(chart);
			chart.series_symbol_sizes = vec![6.0; chart.series_list.len()];
			chart.svg().map_err(|e| e.to_string())
		},
		other => Err(format!(
			"Unsupported chart kind '{}'. Use one of: line, area, bar, horizontal_bar, pie, scatter.",
			other
		)),
	}
}

/// Hide the legend when there's just one auto-named series (it adds noise).
fn write_chart(svg: &str, format: &str, kind: &str, opts: &ChartOpts) -> Value {
	let dir = data_dir().join("charts");
	if !dir.exists() {
		fs::create_dir_all(&dir).unwrap_or(());
	}
	// Short human-readable ID (e.g. "lipug-mutap"): long digit strings get
	// mistranscribed when the LLM copies the URL into its markdown reply.
	let id = u32_to_proquint(rand::rng().random_range(0..=u32::MAX));

	let (filename, bytes): (String, Vec<u8>) = if format != "png" {
		// Theme-adaptive SVG: transparent background + currentColor chrome so the
		// chat UI (which inlines chart SVGs) can restyle it per browser theme.
		(format!("{}.svg", id), theme_adaptive(svg).into_bytes())
	} else {
		// Render PNG at 2x for crisp text on high-DPI displays
		let png = match svg_to_png_with_size(svg, Some(opts.width as u32 * 2), None) {
			Ok(p) => p,
			Err(e) => return json!({"error": format!("PNG encoding failed: {}", e)}),
		};
		(format!("{}.png", id), png)
	};

	let path: &Path = &dir.join(&filename);
	if let Err(e) = fs::write(path, bytes) {
		return json!({"error": format!("Failed to write chart file: {}", e)});
	}

	json!({
		"id": id,
		"kind": kind,
		"theme": opts.theme,
		// Relative URL, with the service prefix: every door routes `/tavla/`
		// to this service, so the same string works from the shell, a
		// subdomain door and the model's own markdown.
		"url": format!("/tavla/charts/{}", filename)
	})
}

// ============================================================================
// Theme-adaptive SVG post-processing
// ============================================================================

/// Rewrite a themed charts-rs SVG so it adapts to the viewer's color scheme
/// when inlined in the chat UI: the full-canvas background rect is dropped
/// (transparent), and all chart "chrome" (title/labels/legend text, axis and
/// grid lines) becomes `currentColor`. Series colors are left untouched —
/// charts-rs puts chrome strokes on `<g stroke="...">` groups and series
/// strokes/fills on individual shapes, and all text is chrome.
fn theme_adaptive(svg: &str) -> String {
	let svg = strip_background_rect(svg);
	let svg = map_tag_attr(&svg, "<text", "fill", "currentColor");
	// Axis + grid line groups: currentColor at reduced opacity reads well on
	// both light and dark page backgrounds.
	let mut out = String::with_capacity(svg.len());
	let mut rest = svg.as_str();
	while let Some(pos) = rest.find("<g stroke=\"") {
		let vstart = pos + "<g stroke=\"".len();
		let Some(vlen) = rest[vstart..].find('"') else {
			break;
		};
		out.push_str(&rest[..pos]);
		out.push_str("<g stroke=\"currentColor\" stroke-opacity=\"0.35\"");
		rest = &rest[vstart + vlen + 1..];
	}
	out.push_str(rest);
	out
}

/// Remove the first full-canvas `<rect x="0" y="0" .../>` background element.
fn strip_background_rect(svg: &str) -> String {
	if let Some(start) = svg.find("<rect")
		&& let Some(len) = svg[start..].find("/>")
	{
		let tag = &svg[start..start + len + 2];
		if tag.contains("x=\"0\"") && tag.contains("y=\"0\"") {
			return format!("{}{}", &svg[..start], &svg[start + len + 2..]);
		}
	}
	svg.to_string()
}

/// Replace the value of `attr` inside every tag starting with `tag_open`.
fn map_tag_attr(svg: &str, tag_open: &str, attr: &str, new_val: &str) -> String {
	let attr_eq = format!("{}=\"", attr);
	let mut out = String::with_capacity(svg.len());
	let mut rest = svg;
	while let Some(pos) = rest.find(tag_open) {
		let Some(end) = rest[pos..].find('>') else {
			break;
		};
		out.push_str(&rest[..pos]);
		let mut tag = rest[pos..pos + end].to_string();
		if let Some(a) = tag.find(&attr_eq) {
			let vstart = a + attr_eq.len();
			if let Some(vlen) = tag[vstart..].find('"') {
				tag.replace_range(vstart..vstart + vlen, new_val);
			}
		}
		out.push_str(&tag);
		rest = &rest[pos + end..];
	}
	out.push_str(rest);
	out
}

// ============================================================================
// Data normalization
// ============================================================================

const DEFAULT_SERIES_NAME: &str = "Series";

/// Lenient number extraction: JSON numbers, numeric strings, null -> None.
fn as_num(v: &Value) -> Option<f32> {
	match v {
		Value::Number(n) => n.as_f64().map(|f| f as f32),
		Value::String(s) => s.trim().parse::<f32>().ok(),
		_ => None,
	}
}

fn label_of(v: &Value) -> Option<String> {
	match v {
		Value::String(s) => Some(s.clone()),
		Value::Number(n) => Some(n.to_string()),
		_ => None,
	}
}

/// Normalize cartesian data (line/area/bar/hbar/pie) into
/// `(categories, series)`. Label order is preserved as sent.
fn cartesian_series(data: &Value) -> Result<(Vec<String>, Vec<Series>), String> {
	if let Some(arr) = data.as_array() {
		// [[x,y], ...] pairs -> labels from x
		if arr
			.iter()
			.all(|v| v.as_array().is_some_and(|p| p.len() == 2))
			&& !arr.is_empty()
		{
			let mut categories = Vec::new();
			let mut values = Vec::new();
			for pair in arr {
				let p = pair.as_array().unwrap();
				categories.push(label_of(&p[0]).unwrap_or_else(|| categories.len().to_string()));
				values.push(as_num(&p[1]));
			}
			return Ok((categories, vec![Series::new_nullable(
				DEFAULT_SERIES_NAME.to_string(),
				values,
			)]));
		}
		// Plain number array -> 1-based index labels
		let values: Vec<Option<f32>> = arr.iter().map(as_num).collect();
		if values.iter().all(|v| v.is_none()) {
			return Err(format!("Array contains no numbers. {}", DATA_SHAPES_HINT));
		}
		let categories = (1..=values.len()).map(|i| i.to_string()).collect();
		return Ok((categories, vec![Series::new_nullable(
			DEFAULT_SERIES_NAME.to_string(),
			values,
		)]));
	}

	let Some(obj) = data.as_object() else {
		return Err(format!(
			"Data must be an object or array. {}",
			DATA_SHAPES_HINT
		));
	};
	if obj.is_empty() {
		return Err(format!("Empty data. {}", DATA_SHAPES_HINT));
	}

	// {"labels": [...], "values": [...]} — a shape models produce often
	if let (Some(labels), Some(values)) = (
		obj.get("labels").and_then(|v| v.as_array()),
		obj.get("values").and_then(|v| v.as_array()),
	) {
		let categories: Vec<String> = labels
			.iter()
			.enumerate()
			.map(|(i, l)| label_of(l).unwrap_or_else(|| i.to_string()))
			.collect();
		let vals: Vec<Option<f32>> = values.iter().map(as_num).collect();
		if categories.len() != vals.len() {
			return Err(format!(
				"'labels' ({}) and 'values' ({}) must have the same length.",
				categories.len(),
				vals.len()
			));
		}
		return Ok((categories, vec![Series::new_nullable(
			DEFAULT_SERIES_NAME.to_string(),
			vals,
		)]));
	}

	// Multi-series: {"A": {"Mon": 1, ...}, "B": {...}}
	if obj.values().all(|v| v.is_object()) {
		// Union of labels in first-seen order
		let mut categories: Vec<String> = Vec::new();
		for inner in obj.values() {
			for k in inner.as_object().unwrap().keys() {
				if !categories.iter().any(|c| c == k) {
					categories.push(k.clone());
				}
			}
		}
		let series = obj
			.iter()
			.map(|(name, inner)| {
				let inner = inner.as_object().unwrap();
				let values: Vec<Option<f32>> = categories
					.iter()
					.map(|c| inner.get(c).and_then(as_num))
					.collect();
				Series::new_nullable(name.clone(), values)
			})
			.collect();
		return Ok((categories, series));
	}

	// Multi-series arrays: {"A": [1,2,3], "B": [4,5,6]}
	if obj.values().all(|v| v.is_array()) {
		let max_len = obj
			.values()
			.filter_map(|v| v.as_array())
			.map(|a| a.len())
			.max()
			.unwrap_or(0);
		let categories: Vec<String> = (1..=max_len).map(|i| i.to_string()).collect();
		let series = obj
			.iter()
			.map(|(name, vals)| {
				let arr = vals.as_array().unwrap();
				let mut values: Vec<Option<f32>> = arr.iter().map(as_num).collect();
				values.resize(max_len, None);
				Series::new_nullable(name.clone(), values)
			})
			.collect();
		return Ok((categories, series));
	}

	// Simple label -> number map (numbers may arrive as strings)
	let categories: Vec<String> = obj.keys().cloned().collect();
	let values: Vec<Option<f32>> = obj.values().map(as_num).collect();
	if values.iter().all(|v| v.is_none()) {
		return Err(format!("Unsupported data shape. {}", DATA_SHAPES_HINT));
	}
	Ok((categories, vec![Series::new_nullable(
		DEFAULT_SERIES_NAME.to_string(),
		values,
	)]))
}

/// Normalize scatter data into series of flat `[x, y, x, y, ...]` values.
fn scatter_series(data: &Value) -> Result<Vec<Series>, String> {
	// [[x, y], ...] -> single series
	if let Some(arr) = data.as_array() {
		let flat = pairs_to_flat(arr)?;
		return Ok(vec![Series::new(DEFAULT_SERIES_NAME.to_string(), flat)]);
	}

	if let Some(obj) = data.as_object() {
		// {"A": [[x, y], ...], "B": [[x, y], ...]}
		if !obj.is_empty() && obj.values().all(|v| v.is_array()) {
			return obj
				.iter()
				.map(|(name, v)| {
					pairs_to_flat(v.as_array().unwrap()).map(|flat| Series::new(name.clone(), flat))
				})
				.collect();
		}
	}

	// Fall back to cartesian shapes: x = numeric label (or index), y = value
	let (categories, series_list) = cartesian_series(data)?;
	Ok(
		series_list
			.into_iter()
			.map(|s| {
				let mut flat = Vec::with_capacity(s.data.len() * 2);
				for (i, v) in s.data.iter().enumerate() {
					if let Some(y) = v {
						let x = categories
							.get(i)
							.and_then(|c| c.trim().parse::<f32>().ok())
							.unwrap_or(i as f32 + 1.0);
						flat.push(x);
						flat.push(*y);
					}
				}
				Series::new(s.name, flat)
			})
			.collect(),
	)
}

fn pairs_to_flat(arr: &[Value]) -> Result<Vec<f32>, String> {
	let mut flat = Vec::with_capacity(arr.len() * 2);
	for pair in arr {
		let Some(p) = pair.as_array().filter(|p| p.len() == 2) else {
			return Err(
				"Scatter data must be [x,y] pairs, e.g. [[1.0, 2.5], [2.0, 3.1]].".to_string(),
			);
		};
		match (as_num(&p[0]), as_num(&p[1])) {
			(Some(x), Some(y)) => {
				flat.push(x);
				flat.push(y);
			},
			_ => {
				return Err(format!(
					"Scatter pair {} is not numeric. Use [[1.0, 2.5], [2.0, 3.1]].",
					pair
				));
			},
		}
	}
	if flat.is_empty() {
		return Err("Scatter data is empty. Use [[x,y], ...] pairs.".to_string());
	}
	Ok(flat)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn opts() -> ChartOpts {
		ChartOpts {
			title: "Test".to_string(),
			subtitle: String::new(),
			theme: DEFAULT_THEME.to_string(),
			width: 800.0,
			height: 480.0,
		}
	}

	#[test]
	fn test_label_map_preserves_order() {
		let (cats, series) =
			cartesian_series(&json!({"Mon": 5, "Tue": 7, "Fri": 2, "Aardvark": 9})).unwrap();
		// serde_json preserve_order keeps insertion order (NOT alphabetical)
		assert_eq!(cats, vec!["Mon", "Tue", "Fri", "Aardvark"]);
		assert_eq!(series[0].data, vec![
			Some(5.0),
			Some(7.0),
			Some(2.0),
			Some(9.0)
		]);
	}

	#[test]
	fn test_labels_values_shape() {
		let (cats, series) =
			cartesian_series(&json!({"labels": ["Mon", "Tue"], "values": [1.0, "2"]})).unwrap();
		assert_eq!(cats, vec!["Mon", "Tue"]);
		assert_eq!(series[0].data, vec![Some(1.0), Some(2.0)]);
	}

	#[test]
	fn test_multi_series_union_order() {
		let (cats, series) =
			cartesian_series(&json!({"A": {"Mon": 1, "Tue": 2}, "B": {"Tue": 3, "Wed": 4}}))
				.unwrap();
		assert_eq!(cats, vec!["Mon", "Tue", "Wed"]);
		assert_eq!(series.len(), 2);
		assert_eq!(series[0].data, vec![Some(1.0), Some(2.0), None]);
		assert_eq!(series[1].data, vec![None, Some(3.0), Some(4.0)]);
	}

	#[test]
	fn test_number_array_shape() {
		let (cats, series) = cartesian_series(&json!([3, 1, 4])).unwrap();
		assert_eq!(cats, vec!["1", "2", "3"]);
		assert_eq!(series[0].data, vec![Some(3.0), Some(1.0), Some(4.0)]);
	}

	#[test]
	fn test_scatter_pairs() {
		let series = scatter_series(&json!([[1, 2], [3, 4]])).unwrap();
		assert_eq!(series[0].data, vec![
			Some(1.0),
			Some(2.0),
			Some(3.0),
			Some(4.0)
		]);
	}

	#[test]
	fn test_scatter_multi_series_pairs() {
		let series = scatter_series(&json!({"A": [[1, 2]], "B": [[3, 4], [5, 6]]})).unwrap();
		assert_eq!(series.len(), 2);
		assert_eq!(series[1].data.len(), 4);
	}

	#[test]
	fn test_bad_shape_error_has_hint() {
		let err = cartesian_series(&json!("nope")).unwrap_err();
		assert!(err.contains("labels"));
	}

	#[test]
	fn test_render_all_kinds_svg() {
		let data = json!({"Mon": 5, "Tue": 7, "Wed": 3});
		for kind in ["line", "area", "bar", "horizontal_bar", "pie"] {
			let svg =
				render_svg(&data, kind, &opts()).unwrap_or_else(|e| panic!("{kind}: {e}"));
			assert!(svg.starts_with("<svg"), "{kind} did not render svg");
		}
		let svg = render_svg(&json!([[1, 2], [3, 4]]), "scatter", &opts()).unwrap();
		assert!(svg.starts_with("<svg"));
	}

	#[test]
	fn test_run_writes_png() {
		let out = run(
			json!({"data": {"Mon": 5, "Tue": 7}, "kind": "bar", "title": "T", "ylabel": "Sales", "format": "png"}),
			&Default::default(),
		);
		assert!(out.get("error").is_none(), "unexpected error: {}", out);
		let url = out["url"].as_str().unwrap();
		assert!(url.starts_with("/tavla/charts/") && url.ends_with(".png"));
		let path = data_dir()
			.join("charts")
			.join(url.trim_start_matches("/tavla/charts/"));
		let bytes = fs::read(&path).unwrap();
		assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
		let _ = fs::remove_file(path);
	}

	#[test]
	fn test_run_writes_svg() {
		let out = run(
			json!({"data": {"a": 1, "b": 2}, "kind": "pie", "format": "svg", "theme": "dark"}),
			&Default::default(),
		);
		assert!(out.get("error").is_none(), "unexpected error: {}", out);
		let url = out["url"].as_str().unwrap();
		assert!(url.ends_with(".svg"));
		let path = data_dir()
			.join("charts")
			.join(url.trim_start_matches("/tavla/charts/"));
		let content = fs::read_to_string(&path).unwrap();
		assert!(content.starts_with("<svg"));
		let _ = fs::remove_file(path);
	}

	#[test]
	fn test_default_format_is_adaptive_svg() {
		let out = run(
			json!({"data": {"🌞 Mon": 5, "Tue": 7}, "kind": "bar", "title": "Emoji 📊"}),
			&Default::default(),
		);
		assert!(out.get("error").is_none(), "unexpected error: {}", out);
		let url = out["url"].as_str().unwrap();
		assert!(url.ends_with(".svg"), "default format should be svg: {url}");
		let path = data_dir()
			.join("charts")
			.join(url.trim_start_matches("/tavla/charts/"));
		let content = fs::read_to_string(&path).unwrap();
		// Background rect removed, chrome uses currentColor
		assert!(!content.contains("<rect x=\"0\" y=\"0\""));
		assert!(content.contains("<text") && content.contains("fill=\"currentColor\""));
		assert!(content.contains("<g stroke=\"currentColor\" stroke-opacity=\"0.35\""));
		assert!(content.contains("🌞"), "emoji should survive to the svg");
		let _ = fs::remove_file(path);
	}

	#[test]
	fn test_theme_adaptive_keeps_series_colors() {
		let svg = render_svg(
			&json!({"A": {"Mon": 1, "Tue": 4}, "B": {"Mon": 2, "Tue": 3}}),
			"line",
			&opts(),
		)
		.unwrap();
		let adapted = theme_adaptive(&svg);
		// Series stroke colors (on paths/circles) survive
		assert!(
			adapted.contains("stroke=\"#"),
			"series colors were stripped"
		);
		// No themed text fills remain: every <text> tag uses currentColor
		assert!(
			adapted
				.split("<text")
				.skip(1)
				.all(|t| t[..t.find('>').unwrap()].contains("fill=\"currentColor\"")),
			"themed text fills remain"
		);
	}
}
