//! `trend`: read a data file, draw a chart as terminal text.
//!
//! The library returns a [`frame::Frame`] (a grid of styled cells plus the
//! scales used); the binary prints it. See `docs/DESIGN.md`.

pub mod canvas;
pub mod chart;
pub mod cli;
pub mod data;
pub mod error;
pub mod follow;
pub mod frame;
pub mod num;
mod periodrows;
pub mod scale;
mod stats;
pub mod summary;
pub mod theme;
pub mod time;
pub mod versus;
pub mod width;
