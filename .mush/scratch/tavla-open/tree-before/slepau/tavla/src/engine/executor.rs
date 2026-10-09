//! Async tool execution.

use serde_json::Value;
use tokio::sync::mpsc;

use super::context::ToolContext;
use crate::{
	tools::{Runner, find},
	types::{ToolCall, cap_tool_result, truncate_preview},
};

/// A progress update emitted by a tool mid-execution.
/// Forwarded to the client as a `tool_progress` SSE event.
#[derive(Debug, Clone)]
pub struct ToolProgress {
	pub tool_id: String,
	pub data: Value,
}

/// Execute a tool call asynchronously, reporting progress updates via `progress_tx`.
///
/// Async-native tools run directly on the runtime (so internal fan-out stays
/// concurrent); blocking tools are bridged via `spawn_blocking`.
///
/// `progress_tx` receives `ToolProgress` items as the tool reports status.
///
/// The result is capped at [`crate::types::TOOL_RESULT_MAX`]: this is the one
/// string that becomes a tree node, rides the prompt, crosses the wire and
/// fills the chip, so the ceiling is applied once, here, where all four meet.
pub async fn execute_tool_call(
	call: &ToolCall,
	ctx: &ToolContext,
	progress_tx: Option<&mpsc::UnboundedSender<ToolProgress>>,
) -> String {
	log::info!(
		"Executing tool: {} with args: {}",
		call.function.name,
		truncate_preview(&call.function.arguments, 30)
	);

	let args: Value = match serde_json::from_str(&call.function.arguments) {
		Ok(v) => v,
		Err(e) => return format!("Error parsing arguments: {}", e),
	};

	let Some(spec) = find(&call.function.name, &ctx.who) else {
		return format!("Error: Tool '{}' not found", call.function.name);
	};

	// Wire up the progress channel: tool reports via ctx.report_progress(),
	// we forward each update (tagged with the tool call ID) to progress_tx.
	let (tool_tx, mut tool_rx) = mpsc::unbounded_channel::<Value>();
	let ctx = ctx.clone().with_progress(tool_tx);

	// Drain progress updates concurrently with tool execution.
	// `tool_rx` yields None when `tool_tx` (held by `ctx`) drops — i.e. when
	// the tool finishes — so this naturally completes alongside the tool.
	// MUST run concurrently with the tool (not sequentially) so progress
	// events are forwarded in real time, not buffered until the tool ends.
	let progress_forward = async {
		while let Some(data) = tool_rx.recv().await {
			if let Some(tx) = progress_tx {
				let _ = tx.send(ToolProgress {
					tool_id: call.id.clone(),
					data,
				});
			}
		}
	};

	// Drive the tool and progress forwarder concurrently.
	// `select!` polls both futures on each wake. Normally exec completes
	// first (tool_tx is held by ctx, which is owned by the tool task), then
	// we drain any remaining progress updates.
	//
	// NOTE: `ctx` (which holds a `tool_tx` clone) must be *moved* into the
	// tool future, not cloned — otherwise the lingering clone keeps `tool_rx`
	// open, `progress_forward` never sees `None`, and the post-completion
	// drain at line 77 hangs forever (deadlock). `Runner::Blocking` already
	// does this via `move ||`; the async branch must too.
	let result = match spec.runner {
		Runner::Async(f) => {
			tokio::pin!(progress_forward);
			let mut exec = f(args, ctx);
			let r = tokio::select! {
				r = &mut exec => {
					(&mut progress_forward).await;
					r
				},
				// progress_forward ended first (shouldn't normally happen);
				// don't await it again — just get the result.
				_ = &mut progress_forward => exec.await,
			};
			Ok(r)
		},
		Runner::Blocking(f) => {
			tokio::pin!(progress_forward);
			let mut exec = tokio::task::spawn_blocking(move || f(args, &ctx));
			let r = tokio::select! {
				r = &mut exec => {
					(&mut progress_forward).await;
					r
				},
				_ = &mut progress_forward => exec.await,
			};
			r
		},
	};

	let output = match result {
		Ok(val) => {
			let output_str = if let Some(s) = val.as_str() {
				s.to_string()
			} else {
				val.to_string()
			};

			log::info!(
				"Tool output: {} (total: {} chars)",
				truncate_preview(&output_str, 50),
				output_str.len()
			);

			output_str
		},
		Err(e) => format!("Error executing tool task: {}", e),
	};

	cap_tool_result(output)
}
