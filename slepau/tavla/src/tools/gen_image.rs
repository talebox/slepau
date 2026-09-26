//! Image generation tool using ComfyUI.
//!
//! Generated images are not derivable — same prompt, different image — so
//! they never land in tavla's data dir. Each one is POSTed to kurji **with
//! the asking user's own token**: the image becomes that user's curated
//! kurji record, the conversation references it as `/kurji/<id>`, and the
//! claims reconciler (`crate::claims`) keeps kurji's GC off the bytes.

use std::collections::HashMap;

use common::{knobs, proquint::Quintable};
use futures::StreamExt;
use phf::phf_map;
use rand::RngExt;
use serde_json::{Map, Value, json};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use url::Url;
use uuid::Uuid;

use super::http_client;
use crate::{engine::context::ToolContext, proxy::wire_sentence};

// ============================================================================
// Tool Definition
// ============================================================================

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "gen_image",
			"description": "Generate images from a prompt",
			"parameters": {
				"type": "object",
				"properties": {
					"aspect": {
						"type": "string",
						"description": "Aspect ratio",
						"enum": ["square 1:1", "tall 5:12", "vertical 4:7", "portrait 7:9", "landscape 9:7", "widescreen 7:4", "cinematic 12:5", "icon 1:1"],
						"default": "square 1:1"
					},
					"quantity": {
						"type": "number",
						"description": "How many to generate.",
						"default": 1
					},
					"scale": {
						"type": "string",
						"description": "Image scale",
						"enum": ["small", "medium", "large"],
						"default": "large"
					},
					// "model": {
					// 	"type": "string",
					// 	"description": "Image model",
					// 	"enum": ["general", "juggernaut", "sdxl"],
					// 	"default": "general"
					// },
					"style": {
						"type": "string",
						"description": "Style to apply, ALWAYS use woman for a FEMALE figure; none otherwise",
						"enum": ["woman", "none"],
						"default": "none"
					},
					// "seed": {
					// 	"type": "integer",
					// 	"description": "The noise seed",
					// 	"default": 0
					// },
					"prompt": {
						"type": "string",
						"description": "Description of what the image should contain"
					}
				},
				"required": ["prompt", "style"]
			}
		}
	})
}

// ============================================================================
// Wrapper
// ============================================================================

/// Parsed `gen_image` parameters.
pub struct GenImageParams {
	pub prompt: String,
	pub aspect: String,
	pub scale: String,
	pub style: String,
	pub seed: i64,
	pub quantity: u32,
}

pub fn run(args: Value, ctx: &ToolContext) -> Value {
	let quantity: u32 = args
		.get("quantity")
		.and_then(|v| v.as_u64())
		.unwrap_or(1)
		.clamp(1, 4) as u32;

	// The `woman` style (NSFW LoRAs + explicit rewriting) is off: nsfw is a
	// claim someday, not a server config. Coerced here too so even a stale
	// schema or a model that ignores the enum can't reach it.
	let style_raw = args
		.get("style")
		.and_then(|v| v.as_str())
		.unwrap_or("none")
		.to_string();
	let style = if style_raw == "woman" {
		"none".to_string()
	} else {
		style_raw
	};

	let params = GenImageParams {
		prompt: args
			.get("prompt")
			.and_then(|v| v.as_str())
			.unwrap_or("")
			.to_string(),
		aspect: args
			.get("aspect")
			.and_then(|v| v.as_str())
			.unwrap_or("square 1:1")
			.to_string(),
		scale: args
			.get("scale")
			.and_then(|v| v.as_str())
			.map(|s| s.to_string())
			.unwrap_or_else(|| if quantity > 1 { "medium" } else { "large" }.to_string()),
		style,
		seed: args.get("seed").and_then(|v| v.as_i64()).unwrap_or(0),
		quantity,
	};

	gen_image(&params, ctx)
}

// ============================================================================
// Implementation
// ============================================================================

pub fn gen_image(params: &GenImageParams, ctx: &ToolContext) -> Value {
	let image_gen_url = &ctx.image_gen_url;
	if image_gen_url.is_empty() {
		return json!({"error": "Image generation URL is not configured."});
	}
	let Some(kurji_url) = ctx.kurji_url.as_deref() else {
		return json!({"error": "No kurji on this box; an image needs a media record to live in."});
	};
	let Some(auth_cookie) = ctx.auth_cookie.as_deref() else {
		return json!({"error": "No session to own the image."});
	};

	let parsed_url = match Url::parse(image_gen_url) {
		Ok(url) => url,
		Err(e) => return json!({"error": format!("Invalid image generation URL: {}", e)}),
	};

	let host = parsed_url.host_str().unwrap_or_default();
	let port = parsed_url.port_or_known_default().unwrap_or(80);
	let server_address = format!("{}:{}", host, port);

	let client_id = Uuid::new_v4().to_string();

	let actual_seed = if params.seed == 0 {
		rand::rng().random_range(0..1000000000)
	} else {
		params.seed
	};

	let prompt = if !ctx.upstream_small_url.is_empty() {
		let mut original = params.prompt.clone();
		if params.style == "woman" {
			if rand::rng().random_range(0..100) < 80 {
				original.push_str(", POV");
			}
			if rand::rng().random_range(0..100) < 80 {
				original.push_str(", looking sensually at the camera");
			}
		}
		ctx.report_progress(json!({"status": "rewriting", "detail": original}));
		match rewrite_prompt(&original, &ctx.upstream_small_url, &params.style) {
			Ok(rewritten) => {
				log::info!("rewrote prompt: {:?} -> {:?}", original, rewritten);
				ctx.report_progress(json!({"status": "rewritten", "prompt": rewritten}));
				rewritten
			},
			Err(e) => {
				log::warn!("prompt rewrite failed, using original: {e}");
				ctx.report_progress(json!({"status": "rewrite_failed", "detail": e}));
				original
			},
		}
	} else {
		params.prompt.clone()
	};

	let workflow = prepare_workflow(
		&prompt,
		actual_seed,
		&params.aspect,
		&params.scale,
		&params.style,
		params.quantity,
	);

	let prompt_payload = json!({
		"prompt": workflow,
		"client_id": client_id
	});

	ctx.report_progress(json!({
		"status": "generating",
		"prompt": prompt,
		"quantity": params.quantity,
		"aspect": &params.aspect
	}));

	let res = http_client()
		.post(format!("http://{}/prompt", server_address))
		.json(&prompt_payload)
		.send();

	// What the image model last said, for the settings page to report. An
	// unhappy answer is still an answer; a refused connection is not.
	match &res {
		Ok(_) => knobs::record("models.images", true, ""),
		Err(e) => knobs::record("models.images", false, &wire_sentence(e)),
	}

	let prompt_id = match res {
		Ok(r) => {
			if !r.status().is_success() {
				return json!({"error": format!("ComfyUI Error: {}", r.status())});
			}
			r.json::<Value>()
				.unwrap_or_default()
				.get("prompt_id")
				.and_then(|v| v.as_str())
				.map(|s| s.to_string())
		},
		Err(e) => return json!({"error": format!("Failed to connect to ComfyUI: {}", e)}),
	};

	let prompt_id = match prompt_id {
		Some(id) => id,
		None => return json!({"error": "No prompt_id returned"}),
	};

	let ws_url = format!("ws://{}/ws?clientId={}", server_address, client_id);
	// The socket is the tree's async stack (`tokio-tungstenite`, the
	// workspace pin; `client/src/conn` is the same dial with a session on
	// top). This tool is a `Runner::Blocking`, so it runs on
	// `spawn_blocking` — a runtime handle is current there, and the two
	// await points are driven to completion on it. ComfyUI is a local,
	// plain `ws://` dial; no TLS half is asked for.
	let rt = tokio::runtime::Handle::current();
	let (mut socket, _) = match rt.block_on(connect_async(&ws_url)) {
		Ok(s) => s,
		Err(e) => return json!({"error": format!("WebSocket connection failed: {}", e)}),
	};

	let mut images_output: Vec<Vec<u8>> = Vec::new();
	let mut current_node = String::new();

	loop {
		match rt.block_on(socket.next()) {
			Some(Ok(Message::Text(text))) => {
				let data: Value = serde_json::from_str(text.as_str()).unwrap_or_default();
				let msg_type = data.get("type").and_then(|v| v.as_str()).unwrap_or("");

				if msg_type == "executing"
					&& let Some(d) = data.get("data")
				{
					let msg_prompt_id = d.get("prompt_id").and_then(|v| v.as_str());
					let is_match = msg_prompt_id.is_none_or(|id| id == prompt_id);

					if is_match && let Some(node) = d.get("node") {
						if node.is_null() {
							if msg_prompt_id == Some(&prompt_id) {
								break;
							}
						} else if let Some(node_id) = node.as_str() {
							current_node = node_id.to_string();
						}
					}
				}
			},
			Some(Ok(Message::Binary(bin))) => {
				if current_node == "save_image_websocket_node" && bin.len() > 8 {
					images_output.push(bin[8..].to_vec());
					ctx.report_progress(json!({
						"status": "image",
						"index": images_output.len(),
						"total": params.quantity
					}));
				}
			},
			Some(Err(_)) | None => break,
			_ => {},
		}
	}

	// Each image becomes the user's media record — their token, their file.
	// Media answers with the record, whose `id` is the proquint the
	// conversation (and the UI) reference it by.
	let mut result_images = Vec::new();
	for (i, img_bytes) in images_output.iter().enumerate() {
		let size = img_bytes.len() as u64;
		let res = http_client()
			.post(format!("{}/kurji", kurji_url.trim_end_matches('/')))
			.header(reqwest::header::COOKIE, format!("auth={auth_cookie}"))
			.header(
				reqwest::header::CONTENT_DISPOSITION,
				format!("attachment; filename=\"tavla_{}_{}.png\"", prompt_id, i + 1),
			)
			// The chain is local and tavla speaks for itself
			// (`common::client_ip`).
			.header("x-real-ip", "127.0.0.1")
			.body(img_bytes.clone())
			.send();
		let media: Value = match res.and_then(|r| r.error_for_status()) {
			Ok(r) => r.json().unwrap_or_default(),
			Err(e) => {
				log::error!("couldn't hand a generated image to kurji: {e}");
				result_images.push(json!({"error": format!("Couldn't save the image: {e}")}));
				continue;
			},
		};
		let Some(id) = media.get("id").and_then(|v| v.as_str()).map(String::from) else {
			result_images.push(json!({"error": "Media answered without an id."}));
			continue;
		};
		if let (Some(ip), Ok(id_u64)) = (ctx.ip, u64::from_quint(&id)) {
			common::vreji::log_actor_id_bytes("tavla_image", ip, &ctx.user, id_u64, size);
		}
		result_images.push(json!({
			"id": id,
			// Relative URL: every door routes kurji on the same origin
			"url": format!("/kurji/{}", id)
		}));
	}

	json!(result_images)
}

// ============================================================================
// Workflow Preparation
// ============================================================================

static LORA_NAMES: phf::Map<&'static str, &'static str> = phf_map! {
	"goth" => "gothic.ZIT.safetensors",
	"pussy" => "PussyHelper V0.1 - Z-image.safetensors",
	// "naturalwoman" => "natural_woman.ZIT.safetensors",
	"oiled" => "oiledskin.ZIT.safetensors",
	"pixelart" => "pixel_art_style_z_image_turbo.safetensors",
	"plantcreature" => "plantcreature.ZIT.safetensors",
	// "porn" => "pornmaster435.ZIT.safetensors",
	"posingdynamics" => "posing_dynamics.ZIT.safetensors",
	"skintexture" => "skintexture.ZIT.safetensors",
	"tits" => "TeeKaysTittyTime_GodTierTits_V1-1_ZIT.safetensors",
};

// // For TURBO BF16
// const DEFAULT_WORKFLOW: &str = r#"{
//   "41": { "inputs": { "width": 1024, "height": 1024, "batch_size": 1 }, "class_type": "EmptySD3LatentImage" },
//   "44": { "inputs": { "seed": 0, "steps": 12, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "denoise": 1, "model": ["47", 0], "positive": ["45", 0], "negative": ["42", 0], "latent_image": ["41", 0] }, "class_type": "KSampler" },
//   "45": { "inputs": { "text": "", "clip": ["39", 0] }, "class_type": "CLIPTextEncode" },
//   "42": { "inputs": { "conditioning": ["45", 0] }, "class_type": "ConditioningZeroOut" },
//   "39": { "inputs": { "clip_name": "qwen_3_4b.safetensors", "type": "lumina2", "device": "default" }, "class_type": "CLIPLoader" },
//   "40": { "inputs": { "vae_name": "ae.safetensors" }, "class_type": "VAELoader" },
//   "43": { "inputs": { "samples": ["44", 0], "vae": ["40", 0] }, "class_type": "VAEDecode" },
//   "save_image_websocket_node": { "inputs": { "images": ["43", 0] }, "class_type": "SaveImageWebsocket" },
//   "46": { "inputs": { "unet_name": "z_image_turbo_bf16.safetensors", "weight_dtype": "default" }, "class_type": "UNETLoader" },
//   "47": { "inputs": { "shift": 3, "model": ["46", 0] }, "class_type": "ModelSamplingAuraFlow" }
// }"#;

// For TURBO Q8
const DEFAULT_WORKFLOW: &str = r#"{
  "41": { "inputs": { "width": 1024, "height": 1024, "batch_size": 1 }, "class_type": "EmptySD3LatentImage" },
  "44": { "inputs": { "seed": 0, "steps": 10, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "denoise": 1, "model": ["47", 0], "positive": ["45", 0], "negative": ["42", 0], "latent_image": ["41", 0] }, "class_type": "KSampler" },
  "45": { "inputs": { "text": "", "clip": ["39", 0] }, "class_type": "CLIPTextEncode" },
  "42": { "inputs": { "conditioning": ["45", 0] }, "class_type": "ConditioningZeroOut" },
  "39": { "inputs": { "clip_name": "qwen_3_4b_fp8_mixed.safetensors", "type": "lumina2", "device": "default" }, "class_type": "CLIPLoader" },
  "40": { "inputs": { "vae_name": "ae.safetensors" }, "class_type": "VAELoader" },
  "43": { "inputs": { "samples": ["44", 0], "vae": ["40", 0] }, "class_type": "VAEDecode" },
  "save_image_websocket_node": { "inputs": { "images": ["43", 0] }, "class_type": "SaveImageWebsocket" },
  "46": { "inputs": { "unet_name": "z_image_turbo_int8_convrot.safetensors", "weight_dtype": "default" }, "class_type": "UNETLoader" },
  "47": { "inputs": { "shift": 3, "model": ["46", 0] }, "class_type": "ModelSamplingAuraFlow" }
}"#;

/// Rewrite a user's image prompt into a richer, model-friendly prompt by calling
/// the smaller/faster upstream LLM (`upstream.url_small`). Falls back to the
/// original prompt on any error (caller decides how to handle).
fn rewrite_prompt(
	user_prompt: &str,
	url_small: &str,
	style: &str,
) -> Result<String, String> {
	let endpoint = format!("{}/v1/chat/completions", url_small.trim_end_matches('/'));

	// The explicit/sensual guideline is only injected for the "woman" style.
	let explicit_line = if style == "woman" {
		r#"- **Explicit & Sensual:** Use rich, direct descriptors (e.g. "voluminous", "wet", "sensually smiling", "pussy", "vagina", "boobs", "nipples", "ass").
"#
	} else {
		""
	};

	let system = format!(
		r#"You are a prompt rewriting engine. Structure prompts as: [Shot type & subject & action] + [Age & appearance] + [Clothing & outfit] + [Environment/background] + [Lighting] + [Mood] + [Style/medium] + [Quality constraints].

Guidelines:
{explicit_line}- **Shot & Subject**: shot type (close-up, medium shot, full-body), angle, who/what, where, action.
- **Appearance**: age, 2-4 traits (hair, build, expression, posture).
- **Clothing**: explicit outfit description, color palette.
- **Environment**: simple backgrounds, describe clearly.
- **Lighting**: use specific terms (soft diffused daylight, cinematic warm key light, studio lighting, rim lighting).
- **Mood & Style**: atmosphere, medium (realistic photography, illustration, painting).
- **Quality constraints**: end with "no text, no watermark, no logos, clean (not blurry) image" etc.

Be explicit and descriptive. Use positive phrasing only. Output a single paragraph."#
	);

	let body = json!({
		"stream": false,
		"max_tokens": 6144,
		"enable_thinking": false,
		"messages": [
			{ "role": "system", "content": system },
			{ "role": "user", "content": user_prompt }
		]
	});

	let resp = http_client()
		.post(&endpoint)
		.json(&body)
		.timeout(std::time::Duration::from_secs(120))
		.send();

	// The small model's last word, the same way.
	match &resp {
		Ok(_) => knobs::record("models.small", true, ""),
		Err(e) => knobs::record("models.small", false, &wire_sentence(e)),
	}
	let resp = resp.map_err(|e| format!("rewrite request failed: {e}"))?;

	if !resp.status().is_success() {
		return Err(format!("rewrite upstream returned {}", resp.status()));
	}

	let parsed: Value = resp
		.json()
		.map_err(|e| format!("rewrite response parse failed: {e}"))?;

	parsed
		.get("choices")
		.and_then(|c| c.get(0))
		.and_then(|c| c.get("message"))
		.and_then(|m| m.get("content"))
		.and_then(|c| c.as_str())
		.map(|s| s.trim().to_string())
		.filter(|s| !s.is_empty())
		.ok_or_else(|| "rewrite returned empty content".to_string())
}

fn prepare_workflow(
	prompt_text: &str,
	seed: i64,
	aspect: &str,
	scale: &str,
	style: &str,
	quantity: u32,
) -> Value {
	let mut workflow: Value = serde_json::from_str(DEFAULT_WORKFLOW).unwrap();

	if let Some(node) = workflow.get_mut("45").and_then(|n| n.get_mut("inputs")) {
		node["text"] = json!(prompt_text);
	}

	if let Some(node) = workflow.get_mut("44").and_then(|n| n.get_mut("inputs")) {
		node["seed"] = json!(seed);
	}

	let (w, h) = get_resolution(aspect);
	let (fw, fh) = apply_scale(w, h, scale);
	if let Some(node) = workflow.get_mut("41").and_then(|n| n.get_mut("inputs")) {
		node["width"] = json!(fw);
		node["height"] = json!(fh);
		node["batch_size"] = json!(quantity);
	}

	let loras = parse_style(style);
	apply_loras(&mut workflow, loras);

	workflow
}

fn parse_style(style: &str) -> HashMap<String, f64> {
	let style = style.trim();
	if style == "none" || style == "default" || style.is_empty() {
		return HashMap::new();
	}

	if style == "woman" {
		return HashMap::from([
			("tits".to_string(), 0.3),
			("goth".to_string(), 0.35),
			("posingdynamics".to_string(), 0.3),
			("pussy".to_string(), 0.2),
		]);
	} else if style.contains(':') {
		let mut map = HashMap::new();
		for part in style.split(',') {
			if let Some((name, weight_str)) = part.trim().split_once(':')
				&& let Ok(w) = weight_str.parse::<f64>()
			{
				map.insert(name.trim().to_string(), w);
			}
		}
		return map;
	}

	HashMap::new()
}

fn apply_loras(workflow: &mut Value, loras: HashMap<String, f64>) {
	if loras.is_empty() {
		return;
	}

	let root = match workflow.as_object_mut() {
		Some(o) => o,
		None => return,
	};

	let valid_loras: Vec<(String, f64)> = loras
		.into_iter()
		.filter(|(k, _)| LORA_NAMES.contains_key(k.as_str()))
		.collect();

	if valid_loras.is_empty() {
		return;
	}

	let mut previous_node_id = "46".to_string();

	for (name, strength) in valid_loras.iter() {
		let lora_filename = LORA_NAMES.get(name.as_str()).unwrap();
		let node_id = format!("lora_{}", name);

		let mut inputs = Map::new();
		inputs.insert("lora_name".to_string(), json!(lora_filename));
		inputs.insert("strength_model".to_string(), json!(strength));
		inputs.insert("model".to_string(), json!([previous_node_id, 0]));

		let mut node = Map::new();
		node.insert("inputs".to_string(), Value::Object(inputs));
		node.insert("class_type".to_string(), json!("LoraLoaderModelOnly"));

		root.insert(node_id.clone(), Value::Object(node));
		previous_node_id = node_id;
	}

	if let Some(node47) = root.get_mut("47")
		&& let Some(inputs) = node47.get_mut("inputs")
	{
		inputs["model"] = json!([previous_node_id, 0]);
	}
}

fn get_resolution(aspect: &str) -> (u32, u32) {
	match aspect {
		"tall 5:12" => (640, 1536),
		"vertical 4:7" => (768, 1344),
		"portrait 7:9" => (896, 1152),
		"square 1:1" => (1024, 1024),
		"landscape 9:7" => (1152, 896),
		"widescreen 7:4" => (1344, 768),
		"cinematic 12:5" => (1536, 640),
		"icon 1:1" => (512, 512),
		_ => (1024, 1024),
	}
}

fn apply_scale(w: u32, h: u32, scale: &str) -> (u32, u32) {
	let power = match scale {
		"large" => 1.6,
		"medium" => 1.2,
		"small" => 0.7,
		_ => 1.0,
	};

	let target_w = (w as f64 * power) as u32;
	let target_h = (h as f64 * power) as u32;

	let w_even = target_w - (target_w % 2);
	let h_even = target_h - (target_h % 2);

	(w_even, h_even)
}

#[cfg(test)]
mod tests {
	use axum::{
		Router,
		extract::ws::{Message as Ws, WebSocket, WebSocketUpgrade},
		response::IntoResponse,
		routing::{get, post},
	};
	use tokio::net::TcpListener;

	use super::*;

	/// ComfyUI's `/ws` half: the executing frame that names the save node,
	/// one binary frame with the 8-byte preamble ComfyUI puts in front of
	/// the PNG, and the terminal frame whose node is null.
	async fn comfy_ws(ws: WebSocketUpgrade) -> impl IntoResponse {
		ws.on_upgrade(|mut socket: WebSocket| async move {
			let _ = socket.send(Ws::Text(
				r#"{"type":"executing","data":{"node":"save_image_websocket_node","prompt_id":"p-1"}}"#.into(),
			)).await;
			let mut frame = vec![0u8; 8];
			frame.extend_from_slice(b"png-bytes");
			let _ = socket.send(Ws::Binary(frame.into())).await;
			let _ = socket.send(Ws::Text(
				r#"{"type":"executing","data":{"node":null,"prompt_id":"p-1"}}"#.into(),
			)).await;
		})
	}

	/// kurji's half: refuse anything but the frame's payload, so the test
	/// goes red if the 8-byte preamble is not stripped.
	async fn kurji_upload(body: axum::body::Bytes) -> impl IntoResponse {
		use axum::http::StatusCode;
		if body.as_ref() == b"png-bytes" {
			(StatusCode::OK, r#"{"id":"bafoj"}"#)
		} else {
			(StatusCode::BAD_REQUEST, r#"{"error":"unexpected body"}"#)
		}
	}

	/// A ComfyUI (HTTP `/prompt` + `ws://…/ws`) and a kurji on two loopback
	/// ports; the tool runs in its production shape (`spawn_blocking`) and the
	/// PNG frame it scraped must land as the user's media record.
	#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
	async fn comfy_frames_land_as_images() {
		let comfy = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let comfy_addr = comfy.local_addr().unwrap();
		tokio::spawn(async move {
			let app = Router::new()
				.route(
					"/prompt",
					post(|| async { axum::Json(json!({"prompt_id": "p-1"})) }),
				)
				.route("/ws", get(comfy_ws));
			axum::serve(comfy, app).await.unwrap();
		});

		let kurji = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let kurji_addr = kurji.local_addr().unwrap();
		tokio::spawn(async move {
			let app = Router::new().route("/kurji", post(kurji_upload));
			axum::serve(kurji, app).await.unwrap();
		});

		let ctx = ToolContext {
			image_gen_url: format!("http://{comfy_addr}"),
			kurji_url: Some(format!("http://{kurji_addr}")),
			auth_cookie: Some("test-token".into()),
			..Default::default()
		};
		let params = GenImageParams {
			prompt: "a cat".into(),
			aspect: "square 1:1".into(),
			scale: "large".into(),
			style: "none".into(),
			seed: 7,
			quantity: 1,
		};

		let out = tokio::task::spawn_blocking(move || gen_image(&params, &ctx))
			.await
			.unwrap();

		assert_eq!(out[0]["id"], "bafoj");
		assert_eq!(out[0]["url"], "/kurji/bafoj");
	}
}
