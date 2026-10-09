//! Tavla - OpenAI-compatible LLM proxy with local tool execution.
//!
//! This crate handles:
//! - Proxying chat completions (streaming and non-streaming) to an upstream LLM
//! - Detecting and executing tool calls locally, then re-requesting upstream
//! - Conversation persistence as branching trees serialized to Markdown,
//!   scoped per user
//! - Handing generated images to kurji as the user's own records, and
//!   keeping kurji's reference registry told about them
//! - Attachments (`attachments`): the files a message carries, resolved into
//!   what the model reads — a picture as a part when it can see, a text file
//!   as its default read (`read`), anything else as a link it can talk about
//! - Owning running turns (`turns`), so an answer finishes whether or not
//!   the device that asked is still listening — the turn rides the
//!   transcript view as `pending`, whole on every fetch
//! - A stream of views and pings (`socket`), so every device of a user sees
//!   the same conversations, the same effort, the same answer as it lands
//!   (the contract: docs/tavla_sync.md)
//! - A device's echo landing once (`once`), so a send whose reply was lost
//!   can be retried without appending it twice (`docs/tavla.md` §9, P8)
//!
//! The limit is rustc's trait-solver depth: a turn's state holds the box's
//! (`AppState`) because the box starts its own turn when a mention lands
//! under one (`proxy::chain_after_turn`), and the solver walks that cycle
//! when it decides the driver's future is `Send`. 256 is rustc's own upper
//! bound for the lint that says so.
#![recursion_limit = "256"]

pub mod attachments;
pub mod claims;
pub mod config;
pub mod conversation;
pub mod ends;
pub mod engine;
pub mod naming;
pub mod once;
pub mod proxy;
pub mod read;
pub mod relay;
pub mod serve;
pub mod settings;
pub mod socket;
pub mod tools;
pub mod turns;
pub mod types;

#[cfg(test)]
mod lifecycle;
#[cfg(test)]
mod sync_contract;
#[cfg(test)]
pub(crate) mod test_env;
