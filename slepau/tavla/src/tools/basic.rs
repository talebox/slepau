//! Small self-contained tools: random number, current time, UUID, calculator.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::engine::context::ToolContext;

// ============================================================================
// get_random_number
// ============================================================================

pub fn def_random_number() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "get_random_number",
			"description": "Get a random integer between min and max",
			"parameters": {
				"type": "object",
				"properties": {
					"minimum": {"type": "integer"},
					"maximum": {"type": "integer"}
				},
				"required": ["minimum", "maximum"]
			}
		}
	})
}

pub fn run_random_number(args: Value, _ctx: &ToolContext) -> Value {
	use rand::RngExt;
	let min = args.get("minimum").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
	let max = args.get("maximum").and_then(|v| v.as_i64()).unwrap_or(100) as i32;
	// Swapped bounds would panic random_range
	let (min, max) = if min <= max { (min, max) } else { (max, min) };
	json!(rand::rng().random_range(min..=max))
}

// ============================================================================
// get_current_time
// ============================================================================

pub fn def_current_time() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "get_current_time",
			"description": "Get the current time",
			"parameters": {
				"type": "object",
				"properties": {
					"timezone_name": {"type": "string", "description": "IANA timezone like \"America/New_York\" (not abbreviations like EST). Leave it out for this house's own clock."}
				},
				"required": []
			}
		}
	})
}

pub fn run_current_time(args: Value, _ctx: &ToolContext) -> Value {
	// Accept both the documented `timezone_name` and the common slip `timezone`.
	let timezone = args
		.get("timezone_name")
		.or_else(|| args.get("timezone"))
		.and_then(|v| v.as_str())
		.map(str::trim)
		.filter(|z| !z.is_empty());
	let now: DateTime<Utc> = Utc::now();
	// **A model that names no zone is asking about this house**, nothing else
	// (`common::household`): the box's own clock is the household's, and UTC was
	// only ever what the machine fell back to for having no `TZ` — it answered a
	// model asking the time with a family five hours into tomorrow.
	let tz = match timezone {
		Some(named) => match named.parse::<chrono_tz::Tz>() {
			Ok(tz) => tz,
			// A zone it named and this box cannot read is still a sentence, never
			// a quiet answer in some other zone: UTC is what the *machine's* own
			// reading falls back to, and the model is told so.
			Err(_) => {
				return json!({
					"time_utc": now.to_rfc3339(),
					"warning": format!("Unknown timezone '{named}', returning UTC. Use an IANA name like \"America/New_York\"."),
				});
			},
		},
		None => common::household::zone(),
	};
	json!(now.with_timezone(&tz).to_rfc3339())
}

// ============================================================================
// generate_uuid
// ============================================================================

pub fn def_generate_uuid() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "generate_uuid",
			"description": "Generate a random UUID v4",
			"parameters": { "type": "object", "properties": {}, "required": [] }
		}
	})
}

pub fn run_generate_uuid(_args: Value, _ctx: &ToolContext) -> Value {
	json!(Uuid::new_v4().to_string())
}

// ============================================================================
// calculate_expression
// ============================================================================

pub fn def_calculate_expression() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "calculate_expression",
			"description": "Calculate a mathematical expression",
			"parameters": {
				"type": "object",
				"properties": { "expression": {"type": "string", "description": "Math expression, e.g. \"2*sin(0.5)+3^2\""} },
				"required": ["expression"]
			}
		}
	})
}

pub fn run_calculate_expression(args: Value, _ctx: &ToolContext) -> Value {
	let expr = args
		.get("expression")
		.and_then(|v| v.as_str())
		.unwrap_or("");
	if expr.trim().is_empty() {
		return json!({"error": "Missing 'expression'. Pass a math string, e.g. \"2*sin(0.5)+3^2\"."});
	}
	match super::calc::eval(expr) {
		Ok(num) => json!(num.to_string()),
		Err(e) => {
			json!({"error": format!("Could not evaluate '{}': {}. Supported: + - * / ^, parentheses, sin/cos/tan/log/exp/sqrt/abs.", expr, e)})
		},
	}
}

#[cfg(test)]
mod tests {
	use chrono::Offset;

	use super::*;

	#[test]
	fn test_random_number_swapped_bounds() {
		// Must not panic when min > max
		let out =
			run_random_number(json!({"minimum": 10, "maximum": 1}), &Default::default());
		let n = out.as_i64().unwrap();
		assert!((1..=10).contains(&n));
	}

	#[test]
	fn test_current_time_accepts_timezone_alias() {
		let out = run_current_time(json!({"timezone": "UTC"}), &Default::default());
		assert!(out.is_string());
	}

	/// **No zone named is this house's own clock** (`common::household`): the box
	/// answered `UTC` here, which told a model asking what the time is here five
	/// hours into tomorrow — and an empty name is *no* name, not a zone.
	#[test]
	fn test_current_time_defaults_to_the_households_clock() {
		let household = common::household::now().offset().fix();
		for args in [
			json!({}),
			json!({"timezone_name": ""}),
			json!({"timezone_name": "  "}),
		] {
			let out = run_current_time(args, &Default::default());
			let said = DateTime::parse_from_rfc3339(out.as_str().unwrap()).unwrap();
			assert_eq!(said.offset().fix(), household, "{out}");
		}
	}

	#[test]
	fn test_current_time_unknown_timezone_warns() {
		let out =
			run_current_time(json!({"timezone_name": "Not/AZone"}), &Default::default());
		assert!(out["warning"].as_str().unwrap().contains("Not/AZone"));
	}

	#[test]
	fn test_calculate_empty_expression_hint() {
		let out = run_calculate_expression(json!({}), &Default::default());
		assert!(out["error"].as_str().unwrap().contains("expression"));
	}

	#[test]
	fn test_calculate_expression_answers_the_number() {
		let out = run_calculate_expression(
			json!({"expression": "1.5 * ((cos(2*π) + 23.0) / 2.0)"}),
			&Default::default(),
		);
		assert_eq!(out.as_str(), Some("18"));
	}

	#[test]
	fn test_calculate_expression_refusal_is_the_tool_shape() {
		let out =
			run_calculate_expression(json!({"expression": "2**3"}), &Default::default());
		let err = out["error"].as_str().unwrap();
		assert!(err.contains("Could not evaluate '2**3'"));
		assert!(err.contains("Supported: + - * / ^"));
	}
}
