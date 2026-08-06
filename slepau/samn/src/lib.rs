//! samn, as a library — so the `talebox` bin can mount its router behind
//! its `samn` feature.
#![feature(linked_list_remove)]
#![feature(linked_list_retain)]

pub mod db;
pub mod ends;
pub mod radio;
pub mod serve;
pub mod socket;
pub mod views;
