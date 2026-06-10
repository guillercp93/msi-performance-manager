//! MSI Performance Manager — shared library crate.
//!
//! This crate exposes the core types, hardware abstraction layer,
//! daemon state, polkit definitions, IPC command handlers, and
//! system tray integration for both the Tauri binary (`main.rs`)
//! and integration tests.

pub mod config;
pub mod daemon;
pub mod diagnostics;
pub mod hardware;
pub mod ipc;
pub mod polkit;
pub mod tray;
