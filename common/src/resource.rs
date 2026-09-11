//! A service's socket surface, as data.
//!
//! Every slepau's `socket.rs` used to route by hand: `split('/')` into a
//! `VecDeque`, `pop_front()` a segment, `if piece == Some("…")`, repeat. Six
//! services, ~7k lines, the same walk in each — and the same names again on
//! the other side of the wire as bare string literals in the app stores, with
//! nothing holding the two together. A rename on one side was silent on the
//! other until a browser tab said `Resource '…' not recognized`.
//!
//! So the surface becomes a table. One row per resource: the path shape with
//! its `{parameters}`, and what the resource *is* — whether a request carries
//! a value and what comes back ([`Mode`]). [`resources!`](crate::resources)
//! writes the enum beside it, so dispatch matches on a variant the compiler
//! can check exhaustively instead of on a string it can't, and adding a
//! resource is one row.
//!
//! **What stays put is the work.** This replaces the walk over a split string
//! and nothing else: `write_journaled`, `ViewPages` and their siblings are
//! domain logic and live where they always did. A table that tried to hold
//! handlers would need every service's context in one signature, which is six
//! exceptions wearing a trench coat.
//!
//! **And the wire does not move.** The strings here are the strings that were
//! there — an app in a tab that hasn't reloaded is talking to this dispatch.
//! [`emit_ts`] hands the same table to the browser so the next tab's literals
//! come from here too.

use std::str::FromStr;

/// What a resource does with a request's value, and what it answers — the two
/// halves are one field because only these five pairings occur, and a row
/// that could claim any of nine would be a row with four unreachable states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
	/// No value in, a value back. What a store subscribes to and re-asks for
	/// when a ping names it.
	Read,
	/// A value in, `Ok`/`Err` back.
	Write,
	/// Both, told apart by whether a value came: `chunks/{id}/value` reads
	/// without one and writes with one, on the same name.
	ReadWrite,
	/// A value in *and* a value back, and not a subscription — the request is
	/// the argument (the union's five).
	Ask,
	/// A name this node only ever **broadcasts** under: `chunks` nudges
	/// everyone to re-ask, `chunks/{id}/value/diff` carries an edit to whoever
	/// holds the old text. A client request for one is not a request, and the
	/// arm that owns the name says what happens to it — silence for a ping, a
	/// refusal by name for a diff, because a client that took a diff for a
	/// value garbles the editor.
	Push,
	/// A name that exists only so the refusal has a reason: the catch-all
	/// that ends a family — `chunks/{id}/value/{under}`, `views/{name?}`.
	///
	/// Without a row the request falls to `Resource '…' not recognized`,
	/// which is true and useless; with one, the arm can say *why* the name is
	/// wrong (a client that took `…/value/diff` for `…/value` garbles the
	/// editor, and that sentence is worth keeping). Not emitted to the
	/// browser: it is a way of getting a name wrong, not a name.
	Refused,
}

impl Mode {
	/// May a request under this name carry a value?
	pub fn takes_value(self) -> bool {
		matches!(self, Mode::Write | Mode::ReadWrite | Mode::Ask)
	}
	/// Does a reply carry one?
	pub fn answers_value(self) -> bool {
		matches!(self, Mode::Read | Mode::ReadWrite | Mode::Ask)
	}
	/// Is this a name the node pushes rather than one a client asks for?
	pub fn is_push(self) -> bool { matches!(self, Mode::Push) }
}

/// One resource: its path shape and what it is.
///
/// `path` is the wire name with `{name}` where a segment varies and
/// `{name?}` for a trailing one that may be absent — `chunks/{id}/value`,
/// `views/well/{root?}`. Everything else is a literal and must match exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
	/// The variant's name, which is also this row's key on the TS side
	/// (snake-cased by [`key_of`]) — unique because enum variants are.
	pub name: &'static str,
	pub path: &'static str,
	pub mode: Mode,
	/// The row's own doc comment, one line, for [`emit_ts`] to carry across.
	/// Empty is allowed and means the TS side gets no comment.
	pub about: &'static str,
}

/// The most `{…}` segments one path may carry. Four is twice the deepest
/// thing on the wire (`chunks/{id}/history/{n}`); [`table_ok`] refuses a
/// table that wants more rather than binding some and dropping the rest.
pub const MAX_PARAMS: usize = 4;

/// A request matched against a table: which row it named, and what its
/// `{…}` segments bound to.
#[derive(Debug)]
pub struct Hit<'a, K: 'static> {
	pub kind: K,
	pub row: &'static Row,
	params: [Option<(&'static str, &'a str)>; MAX_PARAMS],
}

impl<'a, K: Copy> Hit<'a, K> {
	/// What `{name}` bound to — `None` for a `{name?}` the request left off,
	/// and `None` for a name this row doesn't have (a typo in a match arm,
	/// which is the one thing here a compiler can't catch).
	pub fn param(&self, name: &str) -> Option<&'a str> {
		self
			.params
			.iter()
			.flatten()
			.find(|(n, _)| *n == name)
			.map(|(_, v)| *v)
	}

	/// `{name}`, parsed — with the caller's own refusal for a segment that
	/// won't parse.
	///
	/// The wording is the service's and not this module's on purpose: a
	/// refusal goes back over the wire and a client may be reading it, so
	/// `'{v}' is not a ChunkId` stays the sentence chunk always sent.
	pub fn parse<T, F>(&self, name: &str, refuse: F) -> Result<T, String>
	where
		T: FromStr,
		F: FnOnce(&str) -> String,
	{
		let raw = self
			.param(name)
			.ok_or_else(|| format!("'{}' wants a {name}", self.row.path))?;
		raw.parse().map_err(|_| refuse(raw))
	}

	/// [`Hit::parse`] for a `{name?}`: absent is `Ok(None)`, present and
	/// unparseable is still a refusal.
	pub fn parse_opt<T, F>(&self, name: &str, refuse: F) -> Result<Option<T>, String>
	where
		T: FromStr,
		F: FnOnce(&str) -> String,
	{
		match self.param(name) {
			None => Ok(None),
			Some(raw) => raw.parse().map(Some).map_err(|_| refuse(raw)),
		}
	}
}

/// `{name}` → `name`, `{name?}` → `name`, a literal → `None`.
fn param_of(segment: &str) -> Option<&str> {
	let name = segment.strip_prefix('{')?.strip_suffix('}')?;
	Some(name.trim_end_matches(['?', '*']))
}

/// Is this segment one a request may leave off?
fn optional(segment: &str) -> bool { segment.ends_with("?}") }

/// Does this segment take the rest of the resource, slashes and all?
///
/// lanli asks for `facets/<a filesystem path>`, so its parameter is not one
/// segment but everything after the literal. Only a last segment may be a
/// rest — [`table_ok`] refuses a table where one isn't.
fn rest(segment: &str) -> bool { segment.ends_with("*}") }

/// The row `resource` names, with its parameters bound.
///
/// **First match wins**, so a table lists its more specific paths first.
/// `table_ok` is what keeps that true: it refuses a table where an earlier
/// row shadows a later one, which is the only way this rule can bite.
pub fn find<'a, K: Copy>(
	table: &'static [(K, Row)],
	resource: &'a str,
) -> Option<Hit<'a, K>> {
	table.iter().find_map(|(kind, row)| {
		bind(row.path, resource).map(|params| Hit {
			kind: *kind,
			row,
			params,
		})
	})
}

/// One path shape against one request. `None` is "not this row".
fn bind<'a>(
	path: &'static str,
	resource: &'a str,
) -> Option<[Option<(&'static str, &'a str)>; MAX_PARAMS]> {
	let mut params = [None; MAX_PARAMS];
	let mut n = 0;
	let mut bound = |name, value| {
		if n == MAX_PARAMS {
			debug_assert!(false, "'{path}' has more than {MAX_PARAMS} parameters");
			return None;
		}
		params[n] = Some((name, value));
		n += 1;
		Some(())
	};
	let mut pattern = path.split('/');
	let mut given = resource.split('/');
	// Where the next unconsumed segment of `resource` starts, so a `{name*}`
	// can take what is left of the string with its slashes intact.
	let mut at = 0;
	loop {
		let p = pattern.next();
		// A rest parameter swallows everything from here on. Checked before
		// the next segment is pulled, because it is the *string* it wants and
		// not a segment of it.
		if let Some(p) = p.filter(|p| rest(p)) {
			let left = resource.get(at..).filter(|s| !s.is_empty())?;
			bound(param_of(p)?, left)?;
			return Some(params);
		}
		let g = given.next();
		if let Some(g) = g {
			at += g.len() + 1;
		}
		match (p, g) {
			(None, None) => return Some(params),
			// More segments than the shape has: `chunks/{id}/value/diff` is
			// its own row, and anything past a shape that doesn't declare it
			// is not that shape.
			(None, Some(_)) => return None,
			// The request stopped early — only a `{name?}` tail may be missing.
			(Some(p), None) if optional(p) => continue,
			(Some(_), None) => return None,
			(Some(p), Some(g)) => match param_of(p) {
				// An empty segment binds nothing: `chunks//value` is not a note.
				Some(_) if g.is_empty() => return None,
				Some(name) => bound(name, g)?,
				None if p != g => return None,
				None => {},
			},
		}
	}
}

/// Is this table one [`find`] can answer honestly?
///
/// Checks the three things a table can get wrong that nothing else would
/// notice until a resource quietly stopped being reachable:
///
/// - a path with more than [`MAX_PARAMS`] parameters (some would be dropped);
/// - a `{name*}` that isn't the last segment (nothing after one is reached);
/// - two rows with the same path (the second is dead);
/// - a row shadowed by an earlier one — every row must match *itself*, with
///   its parameters filled with a stand-in, and get back its own kind.
///
/// Returns the complaint, or `Ok(())`. Every table's own test calls it; it is
/// not a runtime check, because a bad table is a bug in a source file and not
/// a thing a request can cause.
pub fn table_ok<K: Copy + PartialEq + std::fmt::Debug>(
	table: &'static [(K, Row)],
) -> Result<(), String> {
	for (i, (kind, row)) in table.iter().enumerate() {
		let params = row
			.path
			.split('/')
			.filter(|s| param_of(s).is_some())
			.count();
		if params > MAX_PARAMS {
			return Err(format!(
				"'{}' has {params} parameters, max is {MAX_PARAMS}",
				row.path
			));
		}
		// A `{name*}` takes the rest of the string, so anything the table
		// writes after one is a segment `bind` will never reach.
		if row.path.split('/').rev().skip(1).any(rest) {
			return Err(format!(
				"'{}' has a rest parameter that isn't last",
				row.path
			));
		}
		if let Some((_, dup)) = table.iter().take(i).find(|(_, r)| r.path == row.path) {
			return Err(format!("'{}' is in the table twice", dup.path));
		}
		// The path with every `{…}` filled in — an id-shaped stand-in, so a
		// row whose parameter is really a literal elsewhere still resolves.
		let sample = row
			.path
			.split('/')
			.filter(|s| !optional(s))
			.map(|s| {
				if param_of(s).is_some() {
					"xxxxx_xxxxx"
				} else {
					s
				}
			})
			.collect::<Vec<_>>()
			.join("/");
		match find(table, &sample) {
			Some(hit) if hit.kind == *kind => {},
			Some(hit) => {
				return Err(format!(
					"'{}' is shadowed by '{}' — move it earlier",
					row.path, hit.row.path
				));
			},
			None => return Err(format!("'{}' doesn't match itself ({sample})", row.path)),
		}
	}
	Ok(())
}

/// Declare a service's socket surface: one enum, one table, one `find`.
///
/// ```ignore
/// common::resources! {
///     /// What chunk answers on its socket.
///     pub enum Chunk {
///         /// Your set of notes changed — re-ask your views.
///         Chunks = "chunks" (Push),
///         /// One note's view.
///         Note = "chunks/{id}" (Read),
///         /// Its text: read without a value, written with one.
///         Value = "chunks/{id}/value" (ReadWrite),
///     }
/// }
/// ```
///
/// The doc comment on a row is the row's `about`, so it reaches the generated
/// TS as well as rustdoc — which is the point of writing it once.
#[macro_export]
macro_rules! resources {
	(
		$(#[$table_doc:meta])*
		$vis:vis enum $name:ident {
			$(
				$(#[doc = $about:literal])*
				$variant:ident = $path:literal ($mode:ident)
			),* $(,)?
		}
	) => {
		$(#[$table_doc])*
		#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
		$vis enum $name {
			$( $(#[doc = $about])* $variant, )*
		}

		impl $name {
			/// Every resource this service speaks, in match order.
			pub const TABLE: &'static [($name, $crate::resource::Row)] = &[
				$((
					$name::$variant,
					$crate::resource::Row {
						name: stringify!($variant),
						path: $path,
						mode: $crate::resource::Mode::$mode,
						about: concat!($($about),*),
					},
				),)*
			];

			/// The row this request names, with its `{…}` segments bound.
			pub fn find(resource: &str) -> Option<$crate::resource::Hit<'_, $name>> {
				$crate::resource::find(Self::TABLE, resource)
			}

			/// This resource's path shape — `chunks/{id}/value`.
			pub fn path(self) -> &'static str { self.row().path }

			/// …and the rest of its row.
			pub fn row(self) -> &'static $crate::resource::Row {
				&Self::TABLE
					.iter()
					.find(|(k, _)| *k == self)
					.expect("every variant is in TABLE — the macro wrote both")
					.1
			}
		}
	};
}

/// The same table, for the browser: one exported object per service, each
/// key a resource, each value the wire string or a function that builds it.
///
/// This is the seam W1 exists to close. The app stores held the same names as
/// bare literals — `"views/notes"`, `` `chunks/${id}/value` `` — and nothing
/// connected them to the service that answers. Now the service's table writes
/// them, and a rename that forgets the browser is a diff in a checked-in file
/// rather than a blank panel at runtime.
///
/// `module` is the exported const's name (`CHUNK`), `about` the module's own
/// comment. Push rows are emitted too, and marked: a store needs the name of
/// a ping to know what to re-ask for.
pub fn emit_ts<K: Copy>(module: &str, about: &str, table: &'static [(K, Row)]) -> String {
	let mut out = String::new();
	out.push_str("// Generated from the Rust resource table — do not edit.\n");
	out.push_str("// Regenerate (and check) with the table's own test; it rewrites\n");
	out.push_str("// this file and fails when it was stale, so a rename can't land\n");
	out.push_str("// on one side of the wire only.\n\n");
	out.push_str("/**\n");
	for line in about.lines() {
		out.push_str(&format!(
			" *{}{}\n",
			if line.is_empty() { "" } else { " " },
			line
		));
	}
	out.push_str(" */\n");
	out.push_str(&format!("export const {module} = {{\n"));
	for (_, row) in table {
		// A refusal is not a name anyone should build; it is in the table so
		// the arm that refuses it is reachable and named. The browser gets the
		// resources, not the ways of getting them wrong.
		if row.mode == Mode::Refused {
			continue;
		}
		let key = key_of(row.name);
		let params: Vec<&str> = row.path.split('/').filter_map(param_of).collect();
		// One comment, not two: the row's sentence, and — for a name the node
		// only pushes — a line saying so, because a store that requests one
		// gets an answer it can't use.
		let mut about = Vec::new();
		if !row.about.is_empty() {
			about.push(row.about.trim().to_owned());
		}
		if row.mode.is_push() {
			about
				.push("Broadcast only — the node pushes this name, nobody asks for it.".into());
		}
		if !about.is_empty() {
			out.push_str(&format!("\t/** {} */\n", about.join(" ")));
		}
		if params.is_empty() {
			out.push_str(&format!("\t{key}: {:?},\n", row.path));
			continue;
		}
		// A `{name?}` tail is a TS optional argument, and the segment is left
		// off entirely when it isn't given — `views/well/${root}` with nothing
		// to put in it would ask for `views/well/undefined`, which is a
		// resource nobody answers.
		let tail_optional = row.path.split('/').next_back().is_some_and(optional);
		let args = params
			.iter()
			.enumerate()
			.map(|(i, p)| {
				let last = i + 1 == params.len();
				format!(
					"{p}{}: string | number",
					if last && tail_optional { "?" } else { "" }
				)
			})
			.collect::<Vec<_>>()
			.join(", ");
		let fill = |segments: &[&str]| {
			segments
				.iter()
				.map(|s| match param_of(s) {
					Some(name) => format!("${{{name}}}"),
					None => (*s).to_owned(),
				})
				.collect::<Vec<_>>()
				.join("/")
		};
		let segments: Vec<&str> = row.path.split('/').collect();
		let body = if tail_optional {
			let name = params.last().unwrap();
			format!(
				"{name} == null ? `{}` : `{}`",
				fill(&segments[..segments.len() - 1]),
				fill(&segments)
			)
		} else {
			format!("`{}`", fill(&segments))
		};
		out.push_str(&format!("\t{key}: ({args}) => {body},\n"));
	}
	out.push_str("} as const\n");
	out
}

/// A row's key on the TS side: the variant's name in snake case. Derived and
/// not declared, so the two sides can't drift into two names for one
/// resource, and unique because enum variants are.
pub fn key_of(variant: &str) -> String {
	let mut out = String::with_capacity(variant.len() + 4);
	for (i, c) in variant.char_indices() {
		if c.is_ascii_uppercase() {
			if i > 0 {
				out.push('_');
			}
			out.push(c.to_ascii_lowercase());
		} else {
			out.push(c);
		}
	}
	out
}

/// Write a table's browser copy, and fail when what was there is not what
/// the table says.
///
/// A generator that only writes can never fail, and a checked-in file that
/// only a human remembers to regenerate is stale within the week. So this
/// does both: the file is rewritten either way, and a stale one is an error
/// **with the new text already in the tree** — the fix is to look at the diff
/// and commit it. That is why the file is committed and not gitignored:
/// `web/common/optics/gen/` may be regenerated on demand because nothing
/// *imports* it, but a module the bundle imports must not make a fresh
/// clone's `build web` wait on a cargo test.
pub fn write_ts<K: Copy>(
	path: &str,
	module: &str,
	about: &str,
	table: &'static [(K, Row)],
) -> Result<(), String> {
	let wanted = emit_ts(module, about, table);
	let found = std::fs::read_to_string(path).unwrap_or_default();
	if let Some(dir) = std::path::Path::new(path).parent() {
		std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
	}
	std::fs::write(path, &wanted).map_err(|e| e.to_string())?;
	if found == wanted {
		return Ok(());
	}
	Err(format!(
		"{path} was stale and has been rewritten from the table — review the diff and commit it"
	))
}

#[cfg(test)]
mod tests {
	use super::*;

	crate::resources! {
		/// A stand-in surface with every shape the real ones use.
		pub enum Test {
			/// A ping.
			Things = "things" (Push),
			/// One thing.
			Thing = "things/{id}" (Read),
			/// Its text.
			Value = "things/{id}/value" (ReadWrite),
			/// The push that carries an edit.
			Diff = "things/{id}/value/diff" (Push),
			/// A named view, maybe rooted.
			View = "views/tree/{root?}" (Read),
			/// An argument in, an answer out.
			Ask = "union/pickup" (Ask),
		}
	}

	crate::resources! {
		/// lanli's shape, as a stand-in: a name whose parameter is a whole
		/// filesystem path.
		pub enum Rest {
			/// Every facet.
			Facets = "facets" (Read),
			/// One, by the path it stands for — slashes and all.
			Facet = "facets/{path*}" (Read),
		}
	}

	#[test]
	fn a_literal_path_matches_itself_and_nothing_else() {
		assert_eq!(Test::find("things").unwrap().kind, Test::Things);
		assert!(Test::find("thing").is_none());
		assert!(
			Test::find("things/").is_none(),
			"an empty segment binds nothing"
		);
	}

	#[test]
	fn parameters_bind_by_name() {
		let hit = Test::find("things/babab_dabab/value").unwrap();
		assert_eq!(hit.kind, Test::Value);
		assert_eq!(hit.param("id"), Some("babab_dabab"));
		assert_eq!(hit.param("nope"), None);
	}

	#[test]
	fn depth_is_exact_unless_a_row_says_otherwise() {
		// `…/value/diff` is its own row, so it must not fall into `…/value`
		assert_eq!(Test::find("things/x/value/diff").unwrap().kind, Test::Diff);
		// and nothing past a shape that doesn't declare it
		assert!(Test::find("things/x/value/diff/more").is_none());
		assert!(Test::find("things/x/extra").is_none());
	}

	#[test]
	fn an_optional_tail_may_be_left_off() {
		let bare = Test::find("views/tree").unwrap();
		assert_eq!(bare.kind, Test::View);
		assert_eq!(bare.param("root"), None);
		let rooted = Test::find("views/tree/babab_dabab").unwrap();
		assert_eq!(rooted.param("root"), Some("babab_dabab"));
	}

	#[test]
	fn parse_keeps_the_callers_refusal() {
		let hit = Test::find("things/nope/value").unwrap();
		let err = hit
			.parse::<u64, _>("id", |v| format!("'{v}' is not a ThingId"))
			.unwrap_err();
		assert_eq!(err, "'nope' is not a ThingId");
		let hit = Test::find("views/tree").unwrap();
		assert_eq!(
			hit
				.parse_opt::<u64, _>("root", |v| format!("'{v}' is bad"))
				.unwrap(),
			None
		);
	}

	#[test]
	fn the_stand_in_table_is_well_formed() { table_ok(Test::TABLE).unwrap(); }

	/// The generated shortcut and the row it reads agree — which also keeps
	/// a test-only table's `path`/`row` helpers exercised.
	#[test]
	fn the_path_shortcut_is_the_rows_path() {
		assert_eq!(Test::Value.path(), Test::Value.row().path);
		assert_eq!(Rest::Facet.path(), Rest::Facet.row().path);
	}

	#[test]
	fn table_ok_catches_a_shadowed_row() {
		// `things/{id}` first would swallow a literal `things/count` behind it
		static SHADOWED: &[(u8, Row)] = &[
			(0, Row {
				name: "Thing",
				path: "things/{id}",
				mode: Mode::Read,
				about: "",
			}),
			(1, Row {
				name: "Count",
				path: "things/count",
				mode: Mode::Read,
				about: "",
			}),
		];
		let err = table_ok(SHADOWED).unwrap_err();
		assert!(err.contains("shadowed"), "{err}");
	}

	#[test]
	fn a_rest_parameter_takes_the_slashes_too() {
		// lanli's shape: `facets/<a filesystem path>`. Proving the table can
		// hold a second service's need is how it stays a table and not
		// chunk's router with a table's name on it.
		let hit = Rest::find("facets/notes/2026/trip.md").unwrap();
		assert_eq!(hit.kind, Rest::Facet);
		assert_eq!(hit.param("path"), Some("notes/2026/trip.md"));
		assert_eq!(Rest::find("facets/one").unwrap().param("path"), Some("one"));
		// …and the bare name is still its own row, not an empty rest.
		assert_eq!(Rest::find("facets").unwrap().kind, Rest::Facets);
		assert!(Rest::find("facets/").is_none(), "an empty rest is no path");
	}

	#[test]
	fn table_ok_catches_a_rest_that_isnt_last() {
		static AFTER: &[(u8, Row)] = &[(0, Row {
			name: "Bad",
			path: "facets/{path*}/value",
			mode: Mode::Read,
			about: "",
		})];
		assert!(table_ok(AFTER).unwrap_err().contains("isn't last"));
	}

	#[test]
	fn table_ok_catches_a_repeat() {
		static TWICE: &[(u8, Row)] = &[
			(0, Row {
				name: "A",
				path: "things",
				mode: Mode::Read,
				about: "",
			}),
			(1, Row {
				name: "B",
				path: "things",
				mode: Mode::Push,
				about: "",
			}),
		];
		assert!(table_ok(TWICE).unwrap_err().contains("twice"));
	}

	#[test]
	fn keys_are_the_variant_name_in_snake_case() {
		assert_eq!(key_of("Chunks"), "chunks");
		assert_eq!(key_of("ValueDiff"), "value_diff");
		assert_eq!(key_of("UnionPickup"), "union_pickup");
	}

	#[test]
	fn the_emitted_module_builds_the_same_strings() {
		let ts = emit_ts("TEST", "A stand-in.", Test::TABLE);
		assert!(ts.contains("things: \"things\","), "{ts}");
		assert!(
			ts.contains("value: (id: string | number) => `things/${id}/value`,"),
			"{ts}"
		);
		assert!(ts.contains("Broadcast only"), "a push says so: {ts}");
		assert!(ts.ends_with("} as const\n"));
	}
}
