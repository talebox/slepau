//! The `calculate_expression` evaluator — `exmex`'s default operator set,
//! with the crate gone.
//!
//! The tool called `exmex::eval_str::<f64>`: the default [`FloatOpsFactory`]
//! operators, no variables, nothing custom. That surface is small, but it is
//! user-facing — a model sends arithmetic and gets text back — so this module
//! keeps the grammar as it was, quirks included, rather than writing a
//! prettier one that answers differently:
//!
//! - the operator list is `exmex`'s: binary `^ * / + - atan2 min max`; unary
//!   `abs signum sin cos tan asin acos atan sinh cosh tanh asinh acosh atanh
//!   floor round ceil trunc fract exp sqrt cbrt ln log2 log10 log` (`log` is
//!   `ln`); the constants `PI`/`π`, `E`/`e`, `TAU`/`τ`;
//! - precedence is its flat evaluator's ranking ([`rank`]): `^` 40 >
//!   `/` 30 > `*` 25 > `-` 10 > `+` 5 > `atan2`/`min`/`max` 0, ties left to
//!   right. So `2*3/4` is `2*(3/4)`, `2+3-4` is `2+(3-4)`, `2^3^2` is
//!   `(2^3)^2`, and a unary operator binds to the operand right after it:
//!   `-2^2` is `(-2)^2`;
//! - division is float (`1/0` is `inf`, `0/0` is `NaN`), a name that is not
//!   one of the operators is refused (variables were never allowed), and the
//!   binary operators also take the call spelling (`min(2,3)`, `atan2(1,1)`,
//!   even `+(1,2)`) — `exmex`'s comma rewrite, kept because it is reachable
//!   from an expression a model can write.
//!
//! Two widenings, both only where `exmex` refused: any ASCII whitespace
//! separates tokens (it skipped only the space character), and the input is
//! trimmed first. One narrowing: nesting deeper than [`MAX_DEPTH`] is
//! refused, where `exmex`'s iterative parse took any depth — a recursive
//! parser that runs off the stack aborts the service, and a model's
//! expression does not nest like that. Everything else is expected to agree
//! expression for expression — the table in the tests below is what was
//! checked against `exmex`, value and text, before it left the graph.

/// One entry of `exmex`'s default f64 operator list.
struct Op {
	repr: &'static str,
	/// The unary function; `None` for binary-only operators.
	unary: Option<fn(f64) -> f64>,
	/// The binary function, priority and commutativity; `None` for
	/// unary-only operators.
	bin: Option<Bin>,
	/// A constant parses as the number it stands for.
	constant: Option<f64>,
}

struct Bin {
	apply: fn(f64, f64) -> f64,
	/// `exmex`'s own priority — not the schoolbook ranking: `/` binds tighter
	/// than `*`, `-` tighter than `+` (see [`rank`]).
	prio: i64,
	commutative: bool,
}

/// `exmex`'s default `f64` operators, in full.
const OPS: &[Op] = &[
	Op {
		repr: "^",
		unary: None,
		constant: None,
		bin: Some(Bin {
			apply: |a, b| a.powf(b),
			prio: 4,
			commutative: false,
		}),
	},
	Op {
		repr: "*",
		unary: None,
		constant: None,
		bin: Some(Bin {
			apply: |a, b| a * b,
			prio: 2,
			commutative: true,
		}),
	},
	Op {
		repr: "/",
		unary: None,
		constant: None,
		bin: Some(Bin {
			apply: |a, b| a / b,
			prio: 3,
			commutative: false,
		}),
	},
	Op {
		repr: "+",
		unary: Some(|a| a),
		constant: None,
		bin: Some(Bin {
			apply: |a, b| a + b,
			prio: 0,
			commutative: true,
		}),
	},
	Op {
		repr: "-",
		unary: Some(|a| -a),
		constant: None,
		bin: Some(Bin {
			apply: |a, b| a - b,
			prio: 1,
			commutative: false,
		}),
	},
	Op {
		repr: "atan2",
		unary: None,
		constant: None,
		bin: Some(Bin {
			apply: |y, x| y.atan2(x),
			prio: 0,
			commutative: false,
		}),
	},
	Op {
		repr: "min",
		unary: None,
		constant: None,
		bin: Some(Bin {
			apply: |y, x| y.min(x),
			prio: 0,
			commutative: false,
		}),
	},
	Op {
		repr: "max",
		unary: None,
		constant: None,
		bin: Some(Bin {
			apply: |y, x| y.max(x),
			prio: 0,
			commutative: false,
		}),
	},
	Op {
		repr: "abs",
		unary: Some(|a| a.abs()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "signum",
		unary: Some(|a| a.signum()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "sin",
		unary: Some(|a| a.sin()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "cos",
		unary: Some(|a| a.cos()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "tan",
		unary: Some(|a| a.tan()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "asin",
		unary: Some(|a| a.asin()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "acos",
		unary: Some(|a| a.acos()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "atan",
		unary: Some(|a| a.atan()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "sinh",
		unary: Some(|a| a.sinh()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "cosh",
		unary: Some(|a| a.cosh()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "tanh",
		unary: Some(|a| a.tanh()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "asinh",
		unary: Some(|a| a.asinh()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "acosh",
		unary: Some(|a| a.acosh()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "atanh",
		unary: Some(|a| a.atanh()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "floor",
		unary: Some(|a| a.floor()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "round",
		unary: Some(|a| a.round()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "ceil",
		unary: Some(|a| a.ceil()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "trunc",
		unary: Some(|a| a.trunc()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "fract",
		unary: Some(|a| a.fract()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "exp",
		unary: Some(|a| a.exp()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "sqrt",
		unary: Some(|a| a.sqrt()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "cbrt",
		unary: Some(|a| a.cbrt()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "ln",
		unary: Some(|a| a.ln()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "log2",
		unary: Some(|a| a.log2()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "log10",
		unary: Some(|a| a.log10()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "log",
		unary: Some(|a| a.ln()),
		bin: None,
		constant: None,
	},
	Op {
		repr: "PI",
		unary: None,
		bin: None,
		constant: Some(std::f64::consts::PI),
	},
	Op {
		repr: "π",
		unary: None,
		bin: None,
		constant: Some(std::f64::consts::PI),
	},
	Op {
		repr: "E",
		unary: None,
		bin: None,
		constant: Some(std::f64::consts::E),
	},
	Op {
		repr: "e",
		unary: None,
		bin: None,
		constant: Some(std::f64::consts::E),
	},
	Op {
		repr: "TAU",
		unary: None,
		bin: None,
		constant: Some(std::f64::consts::TAU),
	},
	Op {
		repr: "τ",
		unary: None,
		bin: None,
		constant: Some(std::f64::consts::TAU),
	},
];

fn def_of(name: &str) -> &'static Op {
	OPS
		.iter()
		.find(|op| op.repr == name)
		.expect("operators are built from OPS")
}

/// The rank the flat evaluator sorts by: `prio * 10`, plus 5 for a
/// commutative operator between two literal numbers. Every operand of a
/// variable-free expression is a literal, so `+` and `*` always carry the
/// bump — which is why `2 min 3 + 4` is `2 min (3+4)` and not `(2 min 3)+4`.
fn rank(bin: &Bin) -> i64 { bin.prio * 10 + if bin.commutative { 5 } else { 0 } }

/// `exmex`'s `RE_VAR_NAME`: what an operator's name may not run into.
fn is_ident_char(c: char) -> bool {
	c.is_ascii_alphanumeric()
		|| c == '_'
		|| ('α'..='ω').contains(&c)
		|| ('Α'..='Ω').contains(&c)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
	Num(f64),
	Op(&'static str),
	Open,
	Close,
	Comma,
}

/// A number literal, `exmex`'s `is_numeric_text`: a run of digits and dots
/// that is either one single digit or holds at most one dot. So `.5` and `4.`
/// are numbers (`f64::from_str` reads both), `1.2.3` is not.
fn number(rest: &str) -> Option<(f64, usize)> {
	let len = rest.len()
		- rest
			.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')
			.len();
	let text = &rest[..len];
	let dots = text.matches('.').count();
	if (len > 1 && dots < 2) || (len == 1 && dots == 0) {
		text.parse::<f64>().ok().map(|v| (v, len))
	} else {
		None
	}
}

/// The longest operator this text starts with — `exmex` sorts its operator
/// list inverse alphabetically and takes the first match, which for a set of
/// names that all start where the text does means the longest. An operator
/// without a binary form that runs into more identifier characters is not a
/// match at all: `sin4` and `e2` are variable names (and variables were
/// refused), while `sin(4)` and `E` are not.
fn operator(rest: &str) -> Option<(&'static Op, usize)> {
	let mut best: Option<(&'static Op, usize)> = None;
	for op in OPS {
		if !rest.starts_with(op.repr) {
			continue;
		}
		if op.bin.is_none()
			&& rest[op.repr.len()..]
				.chars()
				.next()
				.is_some_and(is_ident_char)
		{
			continue;
		}
		if best.is_none_or(|(_, len)| op.repr.len() > len) {
			best = Some((op, op.repr.len()));
		}
	}
	best
}

fn tokenize(expr: &str) -> Result<Vec<Tok>, String> {
	let mut toks = Vec::new();
	let mut rest = expr;
	while let Some(c) = rest.chars().next() {
		match c {
			c if c.is_ascii_whitespace() => rest = &rest[1..],
			'(' => {
				toks.push(Tok::Open);
				rest = &rest[1..];
			},
			')' => {
				toks.push(Tok::Close);
				rest = &rest[1..];
			},
			',' => {
				toks.push(Tok::Comma);
				rest = &rest[1..];
			},
			_ => {
				if let Some((v, len)) = number(rest) {
					toks.push(Tok::Num(v));
					rest = &rest[len..];
				} else if let Some((op, len)) = operator(rest) {
					match op.constant {
						Some(v) => toks.push(Tok::Num(v)),
						None => toks.push(Tok::Op(op.repr)),
					}
					rest = &rest[len..];
				} else if c == '_' || c.is_alphabetic() {
					let name = rest.trim_start_matches(is_ident_char);
					let name = &rest[..rest.len() - name.len()];
					// `exmex::eval_str` parsed variables and then refused the
					// expression for containing them; refusing the name is the
					// same answer one step earlier.
					return Err(format!("`{name}` is not an operator or constant"));
				} else {
					return Err(format!("cannot parse `{rest}`"));
				}
			},
		}
	}
	Ok(toks)
}

struct Parser<'a> {
	tokens: Vec<Tok>,
	/// The text, for error messages that quote what was found.
	text: &'a str,
	pos: usize,
	/// How deep the parser currently is — see [`MAX_DEPTH`].
	depth: usize,
}

/// Deeper nesting than this is refused before the stack can notice. `exmex`
/// parsed its flat node list iteratively and took any depth; a recursive
/// parser that runs off the stack aborts the whole service, and the tool's
/// input comes from a model a user can steer — so the recursion is capped
/// well above any expression a model writes. The one place this is stricter
/// than `exmex` was.
const MAX_DEPTH: usize = 64;

impl Parser<'_> {
	fn peek(&self) -> Option<Tok> { self.tokens.get(self.pos).copied() }

	/// Precedence climbing, left-associative: a binary operator of rank `r`
	/// takes everything of rank `r+1` or higher as its right operand.
	fn expr(&mut self, min: i64) -> Result<f64, String> {
		let mut lhs = self.unary()?;
		while let Some(Tok::Op(name)) = self.peek() {
			let Some(bin) = &def_of(name).bin else { break };
			let r = rank(bin);
			if r < min {
				break;
			}
			self.pos += 1;
			let rhs = self.expr(r + 1)?;
			lhs = (bin.apply)(lhs, rhs);
		}
		Ok(lhs)
	}

	fn unary(&mut self) -> Result<f64, String> {
		if self.depth >= MAX_DEPTH {
			return Err("expression nests too deeply".to_string());
		}
		self.depth += 1;
		let out = self.unary_inner();
		self.depth -= 1;
		out
	}

	fn unary_inner(&mut self) -> Result<f64, String> {
		if let Some(Tok::Op(name)) = self.peek() {
			let op = def_of(name);
			if let Some(f) = op.unary {
				// `-(1,2)` is the comma rewrite's `(1)-(2)`, not unary minus
				// on a broken group; a group without a top-level comma is the
				// ordinary `-(1+2)`.
				if op.bin.is_some() && self.group_has_comma() {
					return self.call(name);
				}
				self.pos += 1;
				return Ok(f(self.unary()?));
			}
			if op.bin.is_some() {
				// A binary-only operator in prefix position is only ever the
				// call spelling, as in `min(2,3)`.
				return self.call(name);
			}
		}
		self.primary()
	}

	/// Is the token after the one under the cursor an opening paren whose
	/// group has a comma at its own depth (not inside a nested one)?
	fn group_has_comma(&self) -> bool {
		if self.tokens.get(self.pos + 1) != Some(&Tok::Open) {
			return false;
		}
		let mut depth = 0usize;
		for tok in &self.tokens[self.pos + 1..] {
			match tok {
				Tok::Open => depth += 1,
				Tok::Close => {
					depth -= 1;
					if depth == 0 {
						return false;
					}
				},
				Tok::Comma if depth == 1 => return true,
				_ => {},
			}
		}
		false
	}

	/// The call spelling of a binary operator: `op(a, b)`.
	fn call(&mut self, name: &str) -> Result<f64, String> {
		self.pos += 1;
		if self.peek() != Some(Tok::Open) {
			return Err(format!("`{name}` needs a `(` here"));
		}
		self.pos += 1;
		let a = self.expr(0)?;
		if self.peek() != Some(Tok::Comma) {
			return Err(format!(
				"`{name}(…, …)` takes two arguments, comma-separated"
			));
		}
		self.pos += 1;
		let b = self.expr(0)?;
		if self.peek() != Some(Tok::Close) {
			return Err(format!("`{name}(…, …)` takes two arguments"));
		}
		self.pos += 1;
		let bin = def_of(name).bin.as_ref().expect("callers pass a binary op");
		Ok((bin.apply)(a, b))
	}

	fn primary(&mut self) -> Result<f64, String> {
		match self.peek() {
			Some(Tok::Num(v)) => {
				self.pos += 1;
				Ok(v)
			},
			Some(Tok::Open) => {
				self.pos += 1;
				let v = self.expr(0)?;
				if self.peek() != Some(Tok::Close) {
					return Err("unbalanced parentheses".to_string());
				}
				self.pos += 1;
				Ok(v)
			},
			_ => Err(format!("expected a number in `{}`", self.text)),
		}
	}
}

/// Evaluates `expr` the way `exmex::eval_str::<f64>` did: the same operators,
/// the same precedence, the same answers. `Err` is the tool's refusal path —
/// text for the model, never a panic.
pub(crate) fn eval(expr: &str) -> Result<f64, String> {
	let expr = expr.trim();
	let mut parser = Parser {
		tokens: tokenize(expr)?,
		text: expr,
		pos: 0,
		depth: 0,
	};
	let value = parser.expr(0)?;
	if parser.pos < parser.tokens.len() {
		return Err(format!(
			"unexpected {:?} in `{}`",
			parser.tokens[parser.pos], expr
		));
	}
	Ok(value)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The parity table: expression, the text the tool hands a model. Every
	/// expected value is `exmex`'s own answer (`f64::to_string` of
	/// `exmex::eval_str::<f64>`), checked expression by expression — this list,
	/// and 18,060 generated ones — before the crate left the graph.
	const TABLE: &[(&str, &str)] = &[
		("1+2", "3"),
		("2*3+4", "10"),
		("2+3*4", "14"),
		("2^3^2", "64"),
		("-2^2", "4"),
		("2^-2", "0.25"),
		("2^-3^2", "0.015625"),
		("10/4", "2.5"),
		("1/0", "inf"),
		("-1/0", "-inf"),
		("0/0", "NaN"),
		("0.1+0.2", "0.30000000000000004"),
		// `-` binds tighter than `+`, so this is `0.1 + (0.2 - 0.3)`, not
		// `(0.1 + 0.2) - 0.3`: the flat evaluator's ranking, kept exactly.
		("0.1+0.2-0.3", "0.000000000000000027755575615628914"),
		("0.1*0.2/0.3", "0.06666666666666668"),
		("2*3/4", "1.5"),
		("8/4/2", "1"),
		("2-3+4", "3"),
		("2+3-4", "1"),
		("1.5 * ((1+2) * 3)", "13.5"),
		("1.5 * ((cos(2*π) + 23.0) / 2.0)", "18"),
		("+5", "5"),
		("--3", "3"),
		("-(-3)", "3"),
		("- - 3", "3"),
		("sin(0)", "0"),
		("cos(0)", "1"),
		("tan(0)", "0"),
		("abs(-3)", "3"),
		("signum(-3)", "-1"),
		("sqrt(9)", "3"),
		("cbrt(27)", "3"),
		("exp(0)", "1"),
		("exp(1)", "2.718281828459045"),
		("log(E)", "1"),
		("ln(E)", "1"),
		("log2(8)", "3"),
		("log10(100)", "2"),
		("floor(2.7)", "2"),
		("ceil(2.1)", "3"),
		("round(2.5)", "3"),
		("round(-2.5)", "-3"),
		("trunc(-2.7)", "-2"),
		("fract(-2.7)", "-0.7000000000000002"),
		("asin(1)", "1.5707963267948966"),
		("acos(1)", "0"),
		("atan(1)", "0.7853981633974483"),
		("sinh(0)", "0"),
		("cosh(0)", "1"),
		("tanh(0)", "0"),
		("asinh(1)", "0.881373587019543"),
		("acosh(1)", "0"),
		("atanh(0.5)", "0.5493061443340548"),
		("atan2(1,1)", "0.7853981633974483"),
		("min(2,3)", "2"),
		("max(2,3)", "3"),
		("2 min 3", "2"),
		("2 max 3", "3"),
		// The commutative bump: `+` binds tighter than `min`.
		("2 min 3 + 4", "2"),
		("2 + 3 min 4", "4"),
		("PI", "3.141592653589793"),
		("π", "3.141592653589793"),
		("E", "2.718281828459045"),
		("e", "2.718281828459045"),
		("TAU", "6.283185307179586"),
		("τ", "6.283185307179586"),
		("sin(PI)", "0.00000000000000012246467991473532"),
		("sqrt(2)", "1.4142135623730951"),
		("2 atan2 1", "1.1071487177940904"),
		// The call spelling of a binary operator, `exmex`'s comma rewrite.
		("^(2,3)", "8"),
		("+(1,2)", "3"),
		("-(1,2)", "-1"),
		("*(2,3)", "6"),
		("/(2,4)", "0.5"),
		("min(2,3)*4", "8"),
		("4*min(2,3)", "8"),
		("sin(sin(1))", "0.7456241416655579"),
		("sin 1", "0.8414709848078965"),
		("sin 1 + 2", "2.8414709848078967"),
		("abs -3", "3"),
		("-abs -3", "-3"),
		("2*(3+4)", "14"),
		("(2+3)*(4+5)", "45"),
		(".5 + 4.", "4.5"),
	];

	#[test]
	fn the_parity_table_holds() {
		for &(expr, want) in TABLE {
			match eval(expr) {
				Ok(v) => assert_eq!(v.to_string(), want, "`{expr}`"),
				Err(e) => panic!("`{expr}` should be `{want}`, got: {e}"),
			}
		}
	}

	/// Everything `exmex` refused — `%` is not an operator, a name that is not
	/// in the table is a variable, a comma needs a binary operator to rewrite
	/// — must come back as an error, never a panic or a number.
	const REFUSED: &[&str] = &[
		"1e3",
		"2pi",
		"x",
		"sin4",
		"1.2.3",
		"5%2",
		"2**3",
		"2+",
		"(2+3",
		"2)",
		"",
		"log(8,2)",
		"sin()",
		"()",
		"2 3",
		"min(2)",
		"min(2,3,4)",
		"{x}",
		"sin(PI()",
	];

	#[test]
	fn malformed_input_comes_back_as_an_error() {
		for &expr in REFUSED {
			assert!(eval(expr).is_err(), "`{expr}` should be refused");
		}
	}

	/// The two documented widenings, each only where `exmex` refused: it
	/// skipped the space character alone, and it did not trim.
	#[test]
	fn whitespace_beyond_spaces_is_the_widening() {
		assert_eq!(eval("2\t+\t3"), Ok(5.0));
		assert_eq!(eval("\n2+3\n"), Ok(5.0));
		assert_eq!(eval(" 2 + 3 "), Ok(5.0));
	}

	/// …and the one narrowing: absurd nesting is refused, not a crash.
	#[test]
	fn absurd_nesting_is_refused_not_a_crash() {
		let ok = format!("{}1{}", "(".repeat(20), ")".repeat(20));
		assert_eq!(eval(&ok), Ok(1.0));

		let parens = format!("{}1{}", "(".repeat(200), ")".repeat(200));
		assert!(eval(&parens).is_err(), "200 deep should be refused");
		let negs = format!("{}1", "-".repeat(200));
		assert!(eval(&negs).is_err(), "200 unary minuses should be refused");
	}
}
