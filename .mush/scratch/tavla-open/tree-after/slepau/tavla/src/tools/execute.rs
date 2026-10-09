//! Shell command execution tool.

use std::process::Command;

use serde_json::{Value, json};

use crate::engine::context::ToolContext;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "execute",
			"description": "Execute a shell command on the host",
			"parameters": {
				"type": "object",
				"properties": {
					"command": {
						"description": "Argv array like [\"ls\",\"-la\"], or a single shell string like \"ls -la | head\" (run via sh -c)",
						"anyOf": [
							{"type": "array", "items": {"type": "string"}},
							{"type": "string"}
						]
					},
					"timeout_seconds": {"type": "integer", "default": 30, "minimum": 1, "maximum": 300}
				},
				"required": ["command"]
			}
		}
	})
}

pub fn run(args: Value, _ctx: &ToolContext) -> Value {
	// Accept both an argv array and a plain shell string (models send either).
	let cmd_vec: Vec<String> = match args.get("command") {
		Some(Value::Array(arr)) => arr
			.iter()
			.filter_map(|x| x.as_str().map(|s| s.to_string()))
			.collect(),
		Some(Value::String(s)) if !s.trim().is_empty() => {
			vec!["sh".to_string(), "-c".to_string(), s.clone()]
		},
		_ => vec![],
	};

	if cmd_vec.is_empty() {
		return json!({"error": "Missing 'command'. Pass an argv array like [\"ls\",\"-la\"] or a shell string like \"ls -la | head\"."});
	}

	let timeout_secs = args
		.get("timeout_seconds")
		.and_then(|v| v.as_u64())
		.unwrap_or(30)
		.clamp(1, 300);

	let mut cmd = Command::new(&cmd_vec[0]);
	if cmd_vec.len() > 1 {
		cmd.args(&cmd_vec[1..]);
	}
	cmd
		.stdout(std::process::Stdio::piped())
		.stderr(std::process::Stdio::piped());

	let mut child = match cmd.spawn() {
		Ok(c) => c,
		Err(e) => return json!({"error": format!("Failed to start '{}': {}", cmd_vec[0], e)}),
	};

	// Drain pipes on threads so a chatty child can't deadlock the poll loop
	fn drain<R: std::io::Read + Send + 'static>(
		pipe: Option<R>,
	) -> std::thread::JoinHandle<Vec<u8>> {
		std::thread::spawn(move || {
			let mut buf = Vec::new();
			if let Some(mut p) = pipe {
				let _ = p.read_to_end(&mut buf);
			}
			buf
		})
	}
	let out_handle = drain(child.stdout.take());
	let err_handle = drain(child.stderr.take());

	let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
	let status = loop {
		match child.try_wait() {
			Ok(Some(status)) => break status,
			Ok(None) => {
				if std::time::Instant::now() >= deadline {
					let _ = child.kill();
					let _ = child.wait();
					return json!({"error": format!("Command timed out after {}s and was killed", timeout_secs)});
				}
				std::thread::sleep(std::time::Duration::from_millis(25));
			},
			Err(e) => return json!({"error": format!("Wait failed: {}", e)}),
		}
	};

	let stdout =
		String::from_utf8_lossy(&out_handle.join().unwrap_or_default()).to_string();
	let stderr =
		String::from_utf8_lossy(&err_handle.join().unwrap_or_default()).to_string();

	let mut s = stdout;
	if !stderr.is_empty() {
		if !s.is_empty() {
			s.push('\n');
		}
		s.push_str(&stderr);
	}
	if !status.success() {
		s.push_str(&format!("\n[exit code: {}]", status.code().unwrap_or(-1)));
	}
	json!(s)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_execute_accepts_shell_string() {
		let out = run(
			json!({"command": "echo hello | tr a-z A-Z"}),
			&Default::default(),
		);
		assert_eq!(out.as_str().unwrap().trim(), "HELLO");
	}

	#[test]
	fn test_execute_timeout_kills() {
		let start = std::time::Instant::now();
		let out = run(
			json!({"command": ["sleep", "10"], "timeout_seconds": 1}),
			&Default::default(),
		);
		assert!(start.elapsed().as_secs() < 5);
		assert!(out["error"].as_str().unwrap().contains("timed out"));
	}

	#[test]
	fn test_execute_reports_exit_code() {
		let out = run(json!({"command": ["false"]}), &Default::default());
		assert!(out.as_str().unwrap().contains("[exit code: 1]"));
	}
}
