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
//!   as words, anything else as a link it can talk about
//! - Owning running turns (`turns`), so an answer finishes whether or not
//!   the device that asked is still listening — the turn rides the
//!   transcript view as `pending`, whole on every fetch
//! - A stream of views and pings (`socket`), so every device of a user sees
//!   the same conversations, the same effort, the same answer as it lands
//!   (the contract: docs/tavla_sync.md)

pub mod attachments;
pub mod claims;
pub mod config;
pub mod conversation;
pub mod ends;
pub mod engine;
pub mod proxy;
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
