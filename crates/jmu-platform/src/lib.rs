#![deny(unsafe_op_in_unsafe_fn)]

mod adapter;
mod log;

pub use adapter::adapters;
pub use log::{append_log, read_logs};
