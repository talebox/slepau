//! Tavla - OpenAI-compatible LLM proxy with local tool execution.
//!
//! This crate handles:
//! - Proxying chat completions (streaming and non-streaming) to an upstream LLM
//! - Detecting and executing tool calls locally, then re-requesting upstream
//! - Conversation persistence as branching trees serialized to Markdown

pub mod config;
pub mod conversation;
pub mod ends;
pub mod engine;
pub mod proxy;
pub mod serve;
pub mod tools;
pub mod types;
