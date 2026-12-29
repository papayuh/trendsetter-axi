//! `trend`: read a data file, draw a chart as terminal text.
//!
//! The library returns a [`frame::Frame`] (a grid of styled cells plus the
//! scales used); the binary prints it. See `docs/DESIGN.md`.

mod breaks;
pub mod canvas;
pub mod chart;
pub mod cli;
pub mod data;
pub mod error;
mod export;
pub mod follow;
pub mod frame;
mod gaps;
pub mod hits;
pub mod num;
mod periodrows;
pub mod scale;
mod stats;
pub mod summary;
pub mod theme;
pub mod time;
pub mod under;
pub mod versus;
pub mod width;
