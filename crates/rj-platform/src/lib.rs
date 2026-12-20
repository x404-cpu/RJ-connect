#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(windows)]
mod adapter;
mod diagnostics;
mod log;

#[cfg(windows)]
pub use adapter::adapters;
pub use diagnostics::{diagnose, export_report};
pub use log::{append_log, read_logs};
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
