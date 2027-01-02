//! pikr's modules as a library, so tests and the `fuzz/` targets can reach
//! its parsers. The binary remains `main.rs`, which drives these modules.
//!
//! This is not a public API: it may change in any release.

#![deny(unsafe_code)]

pub mod app;
pub mod cli;
pub mod config;
pub mod console_attach;
#[cfg(unix)]
pub(crate) mod flatpak;
pub mod modes;
pub(crate) mod picker;
pub(crate) mod state_file;
pub(crate) mod ui;
