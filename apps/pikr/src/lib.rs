//! pikr's modules as a library, so tests and the `fuzz/` targets can reach
//! its parsers. The binary remains `main.rs`, which drives these modules.

#![deny(unsafe_code)]

pub mod app;
pub mod cli;
pub mod config;
pub mod console_attach;
#[cfg(unix)]
pub(crate) mod flatpak;
pub mod modes;
pub(crate) mod picker;
pub(crate) mod ui;
