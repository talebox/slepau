//! **The door**: lanli's one narrow way into the store it no longer holds
//! (`docs/lanli_plan.md` §5.1). The bytes are kurji's own
//! `<home>/library.spine.redb` — a fresh file, nothing read from the old
//! one — and the box that owns it opens every read and every write on this
//! side of the wire.
//!
//! Four calls, and nothing else (the protocol is frozen in the plan):
//!
//! - `GET /librarian/state` — the store, whole, in the export shape
//!   ([`crate::db::DBData`]): what a boot and a rebase read.
//! - `POST /librarian/rows` — a commit's rows and **unstamped** ops. The
//!   counters are the store's own (the door numbers them from the op-log it
//!   holds), which is why the stamping happens there and not here: a
//!   counter minted over here could sort below a fact a peer landed in
//!   between.
//! - `GET /librarian/seq` — one number, the op-log's end. What the sweep
//!   polls to notice the store moved under it.
//! - `POST /librarian/union` — the union verb's remote arm, answering how
//!   many facts were new and the state the rows now say.
//!
//! **Blocking, on purpose and for now.** This is `reqwest::blocking` under
//! lanli's own DB write guard, so at most one thread ever waits on a call —
//! the guard serializes commits — and stage 1 accepts the wait rather than
//! growing an async write path through every door lanli serves. The call
//! itself is loopback: the store is in the same process's sibling service on
//! this box, not across the network.
//!
//! **And off the runtime, because `reqwest::blocking` refuses to be built or
//! driven inside one** — `wait::enter`'s own check panics in a debug build
//! (*cannot drop a runtime in a context where blocking is not allowed*) —
//! while every caller here is in a runtime: lanli's boot, the sweep's tick,
//! a handler under the write guard. [`Door::off_runtime`] is that boundary:
//! the one blocking call rides a plain thread and is joined before the
//! caller goes on. (The same trap took kurji's meaning filters down once —
//! `db::views::lanli_resolve`'s doc keeps the post-mortem.)

use std::time::Duration;

use common::spine::Fact;
use serde::{Deserialize, Serialize};

use super::{
	DBData,
	spine::{Op, Rows, Stamped},
};

/// The one ceiling on a door call: a household store answers in
/// milliseconds, so twenty seconds is a wedged process's worth, not a slow
/// one's.
const TIMEOUT: Duration = Duration::from_secs(20);

/// The name every call proves itself with — `auth::service::mint`'s, and the
/// same token the sweep already speaks to kurji's doors with.
const SERVICE: &str = "lanli";

/// The store, seen from the box that does not hold it.
pub struct Door {
	client: reqwest::blocking::Client,
	base: String,
}

/// `POST /librarian/rows`'s body. `sync` rides in the protocol and the door
/// is durable either way (`DB::commit` commits durably); it is named here
/// only so the wire's shape is the plan's own.
#[derive(Serialize)]
struct RowsBody<'a> {
	author: &'a str,
	sync: bool,
	rows: &'a Rows,
	ops: Vec<&'a Op>,
}

/// `POST /librarian/union`'s body.
#[derive(Serialize)]
struct UnionBody<'a> {
	facts: &'a [Fact<Stamped>],
}

/// …and its answer: how many facts were new, and the state as the rows now
/// say.
#[derive(Deserialize)]
pub struct United {
	pub landed: usize,
	pub data: DBData,
}

#[derive(Deserialize)]
struct Seq {
	seq: u64,
}

impl Door {
	/// **One blocking call, off the runtime.** `reqwest::blocking` panics
	/// when its client is built *or driven* from inside a tokio runtime
	/// context (its `wait::enter` assert), and every caller of this file is
	/// in one. A plain thread has no runtime context, so the call rides one
	/// and is joined before the caller goes on holding whatever it holds.
	fn off_runtime<T: Send>(call: impl FnOnce() -> T + Send) -> T {
		std::thread::scope(|scope| {
			scope
				.spawn(call)
				.join()
				.expect("the door's own thread panicked")
		})
	}

	/// Builds the one client every call shares. The base URL is whatever
	/// lanli's `kurji_url()` answered, trailing slash and all.
	pub fn connect(base: &str) -> Result<Self, String> {
		let client = Self::off_runtime(|| {
			reqwest::blocking::Client::builder()
				.timeout(TIMEOUT)
				.build()
		})
		.map_err(|e| format!("lanli's door client didn't build: {e}"))?;
		Ok(Self {
			client,
			base: base.trim_end_matches('/').to_string(),
		})
	}

	/// One authenticated GET, parsed.
	fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, String> {
		let (status, body) = Self::off_runtime(|| {
			let res = self
				.client
				.get(format!("{}{path}", self.base))
				.bearer_auth(auth::service::mint(SERVICE))
				.send()
				.map_err(|e| format!("The librarian's door at {} didn't open: {e}", self.base))?;
			let status = res.status();
			let body = res.text().unwrap_or_default();
			Ok::<_, String>((status, body))
		})?;
		if !status.is_success() {
			return Err(format!(
				"The librarian's door at {} refused {path}: {status}: {body}",
				self.base
			));
		}
		serde_json::from_str(&body).map_err(|e| {
			format!(
				"The librarian's door at {} answered {path} with something else: {e}",
				self.base
			)
		})
	}

	/// One authenticated POST, the sentence of a refusal handed back whole.
	fn post<B: Serialize + Sync, T: serde::de::DeserializeOwned>(
		&self,
		path: &str,
		body: &B,
	) -> Result<T, String> {
		let (status, text) = Self::off_runtime(|| {
			let res = self
				.client
				.post(format!("{}{path}", self.base))
				.bearer_auth(auth::service::mint(SERVICE))
				.json(body)
				.send()
				.map_err(|e| format!("The librarian's door at {} didn't open: {e}", self.base))?;
			let status = res.status();
			let text = res.text().unwrap_or_default();
			Ok::<_, String>((status, text))
		})?;
		if !status.is_success() {
			return Err(format!(
				"The librarian's door at {} refused {path}: {status}: {text}",
				self.base
			));
		}
		serde_json::from_str(&text).map_err(|e| {
			format!(
				"The librarian's door at {} answered {path} with something else: {e}",
				self.base
			)
		})
	}

	/// The store, whole — what a boot and a rebase read.
	pub fn state(&self) -> Result<DBData, String> { self.get("/librarian/state") }

	/// **One commit**: the rows, and the ops they are the cache of,
	/// unstamped. The door numbers them from the store's own op-log.
	pub fn rows(&self, rows: &Rows, ops: &[Stamped], author: &str) -> Result<(), String> {
		let body = RowsBody {
			author,
			sync: true,
			rows,
			ops: ops.iter().map(|stamped| &stamped.op).collect(),
		};
		self
			.post::<_, serde_json::Value>("/librarian/rows", &body)
			.map(|_| ())
	}

	/// Where the op-log ends: one number, and the sweep's per-tick ask.
	pub fn seq(&self) -> Result<u64, String> {
		self.get::<Seq>("/librarian/seq").map(|seq| seq.seq)
	}

	/// The union verb's remote arm: adopt, fold and materialize happen in
	/// the box that holds the log, and what comes back is the state the
	/// rows now say.
	pub fn union(&self, facts: &[Fact<Stamped>]) -> Result<United, String> {
		self.post("/librarian/union", &UnionBody { facts })
	}
}
