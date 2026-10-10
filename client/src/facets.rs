//! The facet view client (docs/anchor.md M4, "the mount") — how a mount
//! renders the library's derived rooms (`by-date/`, `by-kind/`, `dups/`)
//! without the librarian ever being required.
//!
//! kurji serves its views over its socket (`/kurji/stream`), not HTTP
//! GETs, so this client is one-shot request/reply over that socket:
//! connect, ask one resource, take the answer, hang up. A listing is
//! regenerable and cached briefly by the caller, so a connection per
//! fetch is honest at household scale. The shapes are kurji's
//! (`slepau/kurji/src/socket.rs`):
//!
//! - `facets` → `[ { facet, count } ]` — which rooms exist at all.
//! - `facets/<path>` → `{ dirs: [ { name, count } ], files: [ { name,
//!   b3, media, size, mtime } ] }` — leaves are contents, not entries;
//!   the bytes behind a leaf come from the blob door by `b3`
//!   ([`crate::hosts::blob`]), like everything else.

use serde::Deserialize;

/// Where kurji's stream is on a monolithic node, like [`crate::hosts`]'s
/// doors. The two facet resources (`facets`, `facets/<path>`) moved here
/// with the read path (`docs/lanli_plan.md` §5.2).
pub const STREAM: &str = "/kurji/stream";

/// One facet the library holds for the asker, and how much of it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Facet {
	pub facet: String,
	#[serde(default)]
	pub count: u64,
}

/// One derived directory of a view — a year, a month, a kind.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Dir {
	pub name: String,
	#[serde(default)]
	pub count: u64,
}

/// One leaf of a view: content, not an entry — one photo on three old
/// laptops is one row. `mtime` is nanoseconds since epoch, as the source
/// machine reported it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Leaf {
	pub name: String,
	pub b3: String,
	#[serde(default)]
	pub media: String,
	#[serde(default)]
	pub size: u64,
	#[serde(default)]
	pub mtime: u64,
}

/// One view: the next level of directories, or the leaves — kurji never
/// answers both, but the shape doesn't insist.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct View {
	#[serde(default)]
	pub dirs: Vec<Dir>,
	#[serde(default)]
	pub files: Vec<Leaf>,
}

#[cfg(feature = "conn")]
mod wire {
	use std::time::Duration;

	use futures_util::{SinkExt, StreamExt};
	use tokio_tungstenite::tungstenite::Message;

	use super::*;
	use crate::{
		conn::{self, Config},
		proto::{self, MessageType, SocketMessage},
	};

	/// How long one ask may take end to end — a mount must answer, never
	/// hang.
	const PATIENCE: Duration = Duration::from_secs(10);

	fn garbled<E>(_: E) -> String { "lanli's answer didn't make sense".into() }

	/// One request/reply over lanli's socket. `Ok(None)` is lanli saying
	/// "no such view"; `Err` is nobody answering at all (no lanli carried,
	/// no wire) — the caller decides how quiet to be about that.
	async fn ask(
		cfg: &Config,
		token: Option<&str>,
		resource: &str,
	) -> Result<Option<String>, String> {
		tokio::time::timeout(PATIENCE, ask_inner(cfg, token, resource))
			.await
			.map_err(|_| "lanli took too long".to_string())?
	}

	async fn ask_inner(
		cfg: &Config,
		token: Option<&str>,
		resource: &str,
	) -> Result<Option<String>, String> {
		let mut ws = conn::connect(cfg, token).await?;
		let m = SocketMessage {
			id: Some(1),
			resource: resource.into(),
			..Default::default()
		};
		ws.send(Message::Text(proto::to_text(&m).into()))
			.await
			.map_err(|err| format!("couldn't ask lanli: {err}"))?;
		while let Some(frame) = ws.next().await {
			let m = match frame {
				Ok(Message::Text(t)) => proto::from_text(&t),
				// tungstenite answers pings for us; resource pings have no id
				Ok(_) => None,
				Err(err) => return Err(format!("lanli's socket broke: {err}")),
			};
			let Some(m) = m else { continue };
			if m.id != Some(1) {
				continue;
			}
			ws.close(None).await.ok();
			return Ok(match m._type {
				Some(MessageType::Error) => None,
				_ => m.value,
			});
		}
		Err("lanli hung up before answering".into())
	}

	/// The facets that exist for this user. An empty list is a lanli with
	/// nothing derived yet — not an error.
	pub async fn facets(cfg: &Config, token: Option<&str>) -> Result<Vec<Facet>, String> {
		match ask(cfg, token, "facets").await? {
			Some(v) => serde_json::from_str(&v).map_err(garbled),
			None => Ok(Vec::new()),
		}
	}

	/// One view by facet path (`date/2019/07`). `Ok(None)` when there's
	/// nothing there.
	pub async fn view(
		cfg: &Config,
		token: Option<&str>,
		path: &str,
	) -> Result<Option<View>, String> {
		match ask(cfg, token, &format!("facets/{path}")).await? {
			Some(v) => serde_json::from_str(&v).map(Some).map_err(garbled),
			None => Ok(None),
		}
	}
}

#[cfg(feature = "conn")]
pub use wire::{facets, view};

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_view_reads_lanlis_shape() {
		// The dirs level (`facets/date`)
		let v: View =
			serde_json::from_str(r#"{"dirs":[{"name":"2019","count":3}],"files":[]}"#).unwrap();
		assert_eq!(v.dirs[0].name, "2019");
		assert_eq!(v.dirs[0].count, 3);
		assert!(v.files.is_empty());
		// The leaves level (`facets/date/2019/07`)
		let v: View = serde_json::from_str(
			r#"{"dirs":[],"files":[{"name":"lake.jpg","b3":"aa","media":"id_a","size":10,"mtime":9}]}"#,
		)
		.unwrap();
		let f = &v.files[0];
		assert_eq!(
			(
				f.name.as_str(),
				f.b3.as_str(),
				f.media.as_str(),
				f.size,
				f.mtime
			),
			("lake.jpg", "aa", "id_a", 10, 9)
		);
	}

	#[test]
	fn the_facets_list_parses_and_tolerates_more_fields() {
		let list: Vec<Facet> = serde_json::from_str(
			r#"[{"facet":"date","count":1},{"facet":"kind","count":1,"later":true}]"#,
		)
		.unwrap();
		assert_eq!(list.len(), 2);
		assert_eq!(list[0].facet, "date");
	}
}
