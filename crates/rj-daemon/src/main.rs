#![windows_subsystem = "windows"]
mod policy;
mod runtime;
mod session;
#[cfg_attr(target_os = "linux", path = "linux_storage.rs")]
mod storage;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    windows::main()
}

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    let (_tx, rx) = std::sync::mpsc::channel();
    runtime::run(false, String::new(), rx)
}
