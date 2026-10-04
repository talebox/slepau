//! Host system information tool (network, location, hardware snapshot).

use std::{env, fs, process::Command};

use serde_json::{Value, json};

use super::http_client;
use crate::engine::context::ToolContext;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "system_info",
			"description": "Get host system information, including location & public/private ips",
			"parameters": {"type": "object", "properties": {}, "required": []}
		}
	})
}

pub fn run(_args: Value, ctx: &ToolContext) -> Value {
	json!(gen_system_prompt(&ctx.probe_host))
}

fn gen_system_prompt(probe_host: &str) -> String {
	// **"Local" is the household's clock**, not the machine's
	// (`common::household`): a box whose services inherit no `TZ` reads
	// `chrono::Local` as UTC, and the model would be told the house is five
	// hours ahead of the family sitting in it. The UTC line beside it stays
	// UTC on purpose — it is the one reading a machine can compare.
	let now_local = common::household::now()
		.format("%Y-%m-%d %H:%M:%S %Z")
		.to_string();
	let now_utc = chrono::Utc::now()
		.format("%Y-%m-%d %H:%M:%S UTC")
		.to_string();

	let public_ip = get_public_ip().unwrap_or_else(|_| "unknown".to_string());

	// The short hostname is the kernel's own `/proc` node — the same
	// nodename `hostname::get()` asked `gethostname(2)` for. A read that fails
	// falls back to the empty string the old `unwrap_or_default()` produced:
	// this is text for the model, never a panic on the service's path.
	let hostname_short = fs::read_to_string("/proc/sys/kernel/hostname")
		.map(|s| s.trim().to_string())
		.unwrap_or_default();
	let hostname_fqdn = Command::new("hostname")
		.arg("-f")
		.output()
		.ok()
		.and_then(|o| String::from_utf8(o.stdout).ok())
		.map(|s| s.trim().to_string())
		.unwrap_or_else(|| hostname_short.clone());

	let probe_status = if probe_host.is_empty() {
		"(no probe host configured)".to_string()
	} else {
		let ips = resolve_host(probe_host);
		if !ips.is_empty() {
			format!(
				"Host `{}` is reachable (IP(s): {})",
				probe_host,
				ips.join(", ")
			)
		} else {
			format!("Host `{}` is unreachable", probe_host)
		}
	};

	let (ram, cpu) = ram_cpu();
	let devices = block_devices();
	let distro = distro_info();
	let gpus = gpu_info();
	let cwd = env::current_dir()
		.ok()
		.and_then(|p| p.to_str().map(|s| s.to_string()))
		.unwrap_or_default();

	format!(
		"This is a snapshot of the host you run on. Context collected at startup (timestamps are current):\n\n**Date / Time**\n- Local: {now_local}\n- UTC:   {now_utc}\n\n**Network**\n- Public IP: {public_ip}\n- Hostname (short): {hostname_short}\n- Hostname (FQDN):  {hostname_fqdn}\n- {probe_status}.\n\n**Location (derived from public IP)**\n- {location}\n\n**System resources**\n- RAM: {ram}\n- CPU: {cpu}\n\n**Distribution / Kernel**\n- {distro}\n\n**Block devices / disks**\n{devices_str}\n\n**GPU(s) – nvidia-smi**\n{gpus_str}\n\n**Your current directory (pwd)**\n- `{cwd}`",
		location = ip_location(&public_ip),
		devices_str = if devices.is_empty() {
			"- (no block-device info)".to_string()
		} else {
			devices
				.iter()
				.map(|d| format!("- {}", d))
				.collect::<Vec<_>>()
				.join("\n")
		},
		gpus_str = if gpus.is_empty() {
			"- (no NVIDIA GPU detected)".to_string()
		} else {
			gpus
				.iter()
				.map(|g| format!("- {}", g))
				.collect::<Vec<_>>()
				.join("\n")
		},
	)
}

fn get_public_ip() -> Result<String, ()> {
	for url in &[
		"https://api.ipify.org?format=json",
		"https://ifconfig.me/all.json",
		"https://ifconfig.co/json",
	] {
		if let Ok(resp) = http_client()
			.get(*url)
			.timeout(std::time::Duration::from_secs(3))
			.send()
			&& resp.status().is_success()
			&& let Ok(json) = resp.json::<Value>()
			&& let Some(ip) = json.get("ip").or_else(|| json.get("ip_addr"))
			&& let Some(s) = ip.as_str()
		{
			return Ok(s.to_string());
		}
	}
	Err(())
}

fn resolve_host(host: &str) -> Vec<String> {
	if let Ok(output) = Command::new("nslookup").arg(host).output() {
		let out = String::from_utf8_lossy(&output.stdout);
		out
			.lines()
			.filter_map(|l| {
				if l.contains("Address") && !l.contains("#53") {
					l.split_whitespace().last().map(|s| s.to_string())
				} else {
					None
				}
			})
			.collect()
	} else {
		Vec::new()
	}
}

fn ram_cpu() -> (String, String) {
	#[cfg(target_os = "linux")]
	{
		let mem_contents = fs::read_to_string("/proc/meminfo").ok();
		let mem_kb = mem_contents
			.as_ref()
			.and_then(|c| c.lines().find(|l| l.starts_with("MemTotal")))
			.and_then(|l| l.split_whitespace().nth(1))
			.and_then(|v| v.parse::<u64>().ok())
			.map(|kb| format!("{:.1} GiB", kb as f64 / 1024.0 / 1024.0))
			.unwrap_or_else(|| "unknown".to_string());
		let cpu_contents = fs::read_to_string("/proc/cpuinfo").ok();
		let cpu = cpu_contents
			.as_ref()
			.and_then(|c| c.lines().find(|l| l.starts_with("model name")))
			.and_then(|l| l.split(":").nth(1))
			.map(|s| s.trim().to_string())
			.unwrap_or_else(|| "unknown".to_string());
		(mem_kb, cpu)
	}
	#[cfg(not(target_os = "linux"))]
	{
		("unknown".to_string(), "unknown".to_string())
	}
}

fn block_devices() -> Vec<String> {
	#[cfg(target_os = "linux")]
	{
		let out = Command::new("lsblk")
			.args(["-b", "-o", "NAME,SIZE,TYPE,MODEL", "-J"])
			.output();
		if let Ok(o) = out
			&& o.status.success()
			&& let Ok(v) = serde_json::from_slice::<Value>(&o.stdout)
			&& let Some(devs) = v.get("blockdevices").and_then(|d| d.as_array())
		{
			return devs
				.iter()
				.filter_map(|d| {
					let name = d.get("name")?.as_str()?;
					let size_bytes = d.get("size")?.as_str()?.parse::<u64>().ok()?;
					let typ = d.get("type")?.as_str()?;
					let model = d.get("model").and_then(|m| m.as_str()).unwrap_or("");
					let size_gb = size_bytes as f64 / 1024.0 / 1024.0 / 1024.0;
					Some(format!("{name}: {size_gb:.1} GiB ({typ}) {model}"))
				})
				.collect();
		}
		Vec::new()
	}
	#[cfg(not(target_os = "linux"))]
	{
		Vec::new()
	}
}

fn distro_info() -> String {
	// The distribution line `sys_info::os_type()` / `os_release()` gave,
	// spelled the same way. On Linux that crate read
	// `/proc/sys/kernel/ostype` and `…/osrelease` itself; the release is still
	// the latter (its trailing newline trimmed, where the crate `pop`ped it)
	// and the constant says the sysname (std's "linux", `uname`'s "Linux").
	// A read that fails (a non-Linux box, a sandbox without `/proc`) falls
	// back to the empty string the old `unwrap_or_default()` produced: a line
	// in the snapshot, never a panic.
	let os_type = match env::consts::OS {
		"linux" => "Linux",
		"macos" => "Darwin",
		"freebsd" => "FreeBSD",
		other => other,
	};
	let os_release = fs::read_to_string("/proc/sys/kernel/osrelease")
		.map(|s| s.trim().to_string())
		.unwrap_or_default();
	format!("{} {}", os_type, os_release)
}

fn gpu_info() -> Vec<String> {
	if Command::new("which")
		.arg("nvidia-smi")
		.output()
		.ok()
		.is_some_and(|o| o.status.success())
	{
		let out = Command::new("nvidia-smi").arg("-L").output();
		if let Ok(o) = out
			&& o.status.success()
		{
			return String::from_utf8_lossy(&o.stdout)
				.lines()
				.map(|l| l.trim().to_string())
				.collect();
		}
	}
	Vec::new()
}

fn ip_location(ip: &str) -> String {
	if ip == "unknown" {
		return "unknown".to_string();
	}
	let url = format!("https://ipinfo.io/{}/json", ip);
	if let Ok(resp) = http_client()
		.get(&url)
		.timeout(std::time::Duration::from_secs(3))
		.send()
		&& resp.status().is_success()
		&& let Ok(json) = resp.json::<Value>()
	{
		let parts: Vec<_> = [
			json.get("city"),
			json.get("region"),
			json.get("postal"),
			json.get("country"),
		]
		.iter()
		.filter_map(|v| v.and_then(|x| x.as_str()))
		.collect();
		return parts.join(", ");
	}
	"unknown".to_string()
}
