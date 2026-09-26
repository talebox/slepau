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
					"timezone_name": {"type": "string", "description": "IANA timezone like \"America/New_York\" or \"UTC\" (not abbreviations like EST)"}
				},
				"required": ["timezone_name"]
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
		.unwrap_or("UTC");
	let now: DateTime<Utc> = Utc::now();
	match timezone.parse::<chrono_tz::Tz>() {
		Ok(tz) => json!(now.with_timezone(&tz).to_rfc3339()),
		Err(_) => json!({
			"time_utc": now.to_rfc3339(),
			"warning": format!("Unknown timezone '{}', returning UTC. Use an IANA name like \"America/New_York\".", timezone),
		}),
	}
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
