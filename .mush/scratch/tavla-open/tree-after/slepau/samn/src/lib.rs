//! samn, as a library — so the `talebox` bin can mount its router behind
//! its `samn` feature.
//!
//! Every module below is the antenna, and all of them sit behind the
//! `radio` feature (off by default — `Cargo.toml`'s `[features]`): the
//! radio wants `/dev/gpiochip0`, a family node has none, and
//! `linux-embedded-hal`'s subtree is ~10 packages every bare `cargo build
//! --workspace` would otherwise compile. Feature off, this lib is
//! deliberately empty and the `samn` bin is skipped by its
//! `required-features` — so the price of the antenna is paid only by a
//! build that asks for it.

#[cfg(feature = "radio")]
pub mod db;
#[cfg(feature = "radio")]
pub mod ends;
#[cfg(feature = "radio")]
pub mod radio;
#[cfg(feature = "radio")]
pub mod serve;
#[cfg(feature = "radio")]
pub mod socket;
#[cfg(feature = "radio")]
pub mod views;
