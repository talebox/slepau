//! Weather tool: Open-Meteo forecast + Nominatim geocoding.

use serde::Deserialize;
use serde_json::{Value, json};

use super::http_client;
use crate::engine::context::ToolContext;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "weather",
			"description": "Get current conditions and a daily forecast for a location. Returns temperature, feels-like, humidity, precipitation, wind, and a decoded weather description — no field selection needed.",
			"parameters": {
				"type": "object",
				"properties": {
					"location": { "type": "string", "description": "Location as a STRING: city name (\"Boston, MA\"), address, \"lat,lon\", or postal code. Zip codes MUST be quoted strings (\"02149\") to preserve leading zeros. 5-digit zips are assumed to be US." },
					"forecast_days": { "type": "integer", "description": "Days of daily forecast (0 = current conditions only)", "minimum": 0, "maximum": 16, "default": 3 },
					"units": { "type": "string", "enum": ["metric", "imperial"], "default": "metric" },
					"hourly": { "type": "boolean", "description": "Also include an hourly forecast (verbose; only when needed)", "default": false }
				},
				"required": ["location"]
			}
		}
	})
}

#[derive(Deserialize, Debug)]
struct GeocodeResult {
	lat: String,
	lon: String,
	display_name: Option<String>,
	address: Option<GeocodeAddress>,
}

#[derive(Deserialize, Debug)]
struct GeocodeAddress {
	country_code: Option<String>,
}

fn geocode(address: &str) -> Result<(f64, f64, String, String, String), String> {
	let mut query = vec![
		("q", address.to_string()),
		("format", "json".to_string()),
		("addressdetails", "1".to_string()),
		("limit", "1".to_string()),
	];
	// Bare 5-digit zips are ambiguous worldwide (02149 is also a Kyiv postal
	// district); the zero-padding heuristic upstream is US-specific, so bias US.
	if address.len() == 5 && address.chars().all(|c| c.is_ascii_digit()) {
		query.push(("countrycodes", "us".to_string()));
	}
	let resp = http_client()
		.get("https://nominatim.openstreetmap.org/search")
		.header("User-Agent", "WeatherTool/2.0 (LLM-friendly)")
		.query(&query)
		.send()
		.map_err(|e| e.to_string())?;

	if !resp.status().is_success() {
		return Err(format!("Geocoding API error: {}", resp.status()));
	}

	let results: Vec<GeocodeResult> = resp
		.json()
		.map_err(|e| format!("Failed to parse geocode response: {}", e))?;

	if let Some(first) = results.first() {
		let lat = first.lat.parse::<f64>().unwrap_or(0.0);
		let lon = first.lon.parse::<f64>().unwrap_or(0.0);
		let display_name = first
			.display_name
			.clone()
			.unwrap_or_else(|| address.to_string());
		let country = first
			.address
			.as_ref()
			.and_then(|a| a.country_code.clone())
			.unwrap_or_default()
			.to_uppercase();

		Ok((lat, lon, display_name, country, "auto".to_string()))
	} else {
		Err(format!(
			"Could not geocode '{}'. Try a more specific query, e.g. \"Everett, MA\" or a 5-digit zip as a string like \"02149\".",
			address
		))
	}
}

pub fn run(args: Value, _ctx: &ToolContext) -> Value {
	// Accept strings and bare numbers (models often send zip codes as JSON
	// numbers, which strips leading zeros: 02149 -> 2149).
	let location = match args.get("location") {
		Some(Value::String(s)) => s.trim().to_string(),
		Some(Value::Number(n)) => n.to_string(),
		_ => String::new(),
	};
	if location.is_empty() {
		return json!({"error": "Missing 'location'. Pass it as a string, e.g. \"02149\", \"Boston, MA\" or \"48.85,2.35\". Zip codes must be quoted strings to keep leading zeros."});
	}
	// A 3-4 digit "zip" almost certainly lost its leading zero(s) in JSON.
	let location = if location.len() < 5 && location.chars().all(|c| c.is_ascii_digit()) {
		format!("{:0>5}", location)
	} else {
		location
	};
	let location = location.as_str();

	let forecast_days = args
		.get("forecast_days")
		.and_then(|v| v.as_u64())
		.unwrap_or(3) as i32;
	let units = args
		.get("units")
		.and_then(|v| v.as_str())
		.unwrap_or("metric");
	let include_hourly = args
		.get("hourly")
		.and_then(|v| v.as_bool())
		.unwrap_or(false);

	// Fixed, known-valid Open-Meteo variable sets. Letting the model pick
	// variable names caused silent API rejections (e.g. "temperature" instead
	// of "temperature_2m").
	const CURRENT_VARS: &str = "temperature_2m,apparent_temperature,relative_humidity_2m,\
		precipitation,weather_code,wind_speed_10m,wind_direction_10m,cloud_cover";
	const DAILY_VARS: &str = "temperature_2m_max,temperature_2m_min,weather_code,\
		precipitation_sum,precipitation_probability_max,wind_speed_10m_max,sunrise,sunset";
	const HOURLY_VARS: &str =
		"temperature_2m,precipitation_probability,precipitation,weather_code,wind_speed_10m";

	// Geocode
	let (lat, lon, city_name, country, timezone) = match geocode(location) {
		Ok(res) => res,
		Err(e) => return json!({"error": e}),
	};

	let mut params = vec![
		("latitude", lat.to_string()),
		("longitude", lon.to_string()),
		("timezone", timezone),
		("forecast_days", forecast_days.clamp(0, 16).to_string()),
		("current", CURRENT_VARS.to_string()),
	];

	if units == "imperial" {
		params.push(("temperature_unit", "fahrenheit".to_string()));
		params.push(("wind_speed_unit", "mph".to_string()));
		params.push(("precipitation_unit", "inch".to_string()));
	} else {
		params.push(("temperature_unit", "celsius".to_string()));
		params.push(("wind_speed_unit", "kmh".to_string()));
		params.push(("precipitation_unit", "mm".to_string()));
	}

	if forecast_days > 0 {
		params.push(("daily", DAILY_VARS.to_string()));
		if include_hourly {
			params.push(("hourly", HOURLY_VARS.to_string()));
		}
	}

	let resp = http_client()
		.get("https://api.open-meteo.com/v1/forecast")
		.query(&params)
		.send();

	let raw_data: Value = match resp {
		Ok(r) => match r.json() {
			Ok(v) => v,
			Err(e) => return json!({"error": format!("Open-Meteo JSON error: {}", e)}),
		},
		Err(e) => return json!({"error": format!("Open-Meteo request failed: {}", e)}),
	};

	// Open-Meteo signals bad requests in-band: {"error":true,"reason":"..."}
	if raw_data.get("error").and_then(|v| v.as_bool()) == Some(true) {
		let reason = raw_data
			.get("reason")
			.and_then(|v| v.as_str())
			.unwrap_or("unknown");
		return json!({"error": format!("Open-Meteo rejected the request: {}", reason)});
	}

	let mut output = json!({
		"location": {
			"query": location,
			"resolved_name": city_name,
			"country": country,
			"latitude": lat,
			"longitude": lon,
			"elevation": raw_data.get("elevation"),
			"timezone": raw_data.get("timezone"),
		},
		"metadata": {
			"units": units,
			"generationtime_ms": raw_data.get("generationtime_ms"),
			"utc_offset_seconds": raw_data.get("utc_offset_seconds")
		}
	});

	if let Some(c) = raw_data.get("current") {
		output["current_conditions"] = c.clone();
		decode_weather_code(&mut output["current_conditions"]);
		if let Some(u) = raw_data.get("current_units") {
			output["current_conditions"]["_units"] = u.clone();
		}
	}

	if let Some(d) = raw_data.get("daily") {
		let mut rows = pivot_timeseries(d);
		if let Some(arr) = rows.as_array_mut() {
			for row in arr {
				decode_weather_code(row);
			}
		}
		output["daily_forecast"] = rows;
		if let Some(u) = raw_data.get("daily_units") {
			output["daily_units"] = u.clone();
		}
	}

	if let Some(h) = raw_data.get("hourly") {
		output["hourly_forecast"] = pivot_timeseries(h);
		if let Some(u) = raw_data.get("hourly_units") {
			output["hourly_units"] = u.clone();
		}
	}

	output
}

/// Replace a numeric WMO `weather_code` with a human-readable description
/// so the model never has to interpret raw codes.
fn decode_weather_code(obj: &mut Value) {
	let Some(code) = obj.get("weather_code").and_then(|v| v.as_i64()) else {
		return;
	};
	let desc = match code {
		0 => "Clear sky",
		1 => "Mainly clear",
		2 => "Partly cloudy",
		3 => "Overcast",
		45 | 48 => "Fog",
		51 | 53 | 55 => "Drizzle",
		56 | 57 => "Freezing drizzle",
		61 => "Light rain",
		63 => "Moderate rain",
		65 => "Heavy rain",
		66 | 67 => "Freezing rain",
		71 => "Light snow",
		73 => "Moderate snow",
		75 => "Heavy snow",
		77 => "Snow grains",
		80..=82 => "Rain showers",
		85 | 86 => "Snow showers",
		95 => "Thunderstorm",
		96 | 99 => "Thunderstorm with hail",
		_ => "Unknown",
	};
	obj["weather"] = json!(desc);
	if let Some(map) = obj.as_object_mut() {
		map.remove("weather_code");
	}
}

fn pivot_timeseries(data: &Value) -> Value {
	let obj = match data.as_object() {
		Some(o) => o,
		None => return json!([]),
	};

	let times = match obj.get("time").and_then(|v| v.as_array()) {
		Some(t) => t,
		None => return json!([]),
	};

	let len = times.len();
	let keys: Vec<&String> = obj.keys().collect();
	let mut result = Vec::with_capacity(len);

	for i in 0..len {
		let mut row = serde_json::Map::new();
		for k in &keys {
			if let Some(arr) = obj.get(*k).and_then(|v| v.as_array())
				&& let Some(val) = arr.get(i)
				&& !val.is_null()
			{
				row.insert((*k).clone(), val.clone());
			}
		}
		result.push(Value::Object(row));
	}

	Value::Array(result)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_decode_weather_code() {
		let mut v = json!({"weather_code": 63, "temperature_2m": 10.0});
		decode_weather_code(&mut v);
		assert_eq!(v["weather"], "Moderate rain");
		assert!(v.get("weather_code").is_none());
	}

	/// Requires internet access.
	#[test]
	#[ignore]
	fn test_live_weather_zip() {
		let ctx = ToolContext::default();
		// Bare number: models strip leading zeros from zips (02149 -> 2149)
		let out = run(json!({"location": 2149, "units": "imperial"}), &ctx);
		println!("{}", serde_json::to_string_pretty(&out).unwrap());
		assert!(out.get("error").is_none(), "unexpected error: {}", out);
		assert_eq!(out["location"]["country"], "US");
		assert!(
			out["location"]["resolved_name"]
				.as_str()
				.unwrap()
				.contains("Everett")
		);
		assert!(out["current_conditions"]["temperature_2m"].is_number());
		assert!(out["current_conditions"]["weather"].is_string());
		assert!(!out["daily_forecast"].as_array().unwrap().is_empty());
	}
}
