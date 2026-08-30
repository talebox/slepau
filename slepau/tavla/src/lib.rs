//! Tavla - OpenAI-compatible LLM proxy with local tool execution.
//!
//! This crate handles:
//! - Proxying chat completions (streaming and non-streaming) to an upstream LLM
//! - Detecting and executing tool calls locally, then re-requesting upstream
//! - Conversation persistence as branching trees serialized to Markdown,
//!   scoped per user
//! - Handing generated images to media as the user's own records, and
//!   keeping media's reference registry told about them

pub mod claims;
pub mod config;
pub mod conversation;
pub mod ends;
pub mod engine;
pub mod proxy;
pub mod serve;
pub mod tools;
pub mod types;
