#![deny(unsafe_op_in_unsafe_fn)]

mod adapter;
mod diagnostics;
mod log;

pub use adapter::adapters;
pub use diagnostics::{diagnose, export_report};
pub use log::{append_log, read_logs};
