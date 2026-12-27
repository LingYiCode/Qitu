// SPDX-License-Identifier: AGPL-3.0-only
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[path = "manager/mod.rs"]
mod app;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[allow(dead_code)]
mod assets;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod frame;
#[cfg(any(windows, target_os = "linux", target_os = "macos", test))]
#[path = "manager/layout.rs"]
mod layout;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod media;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod platform;

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn main() {
    if let Err(error) = app::run() {
        app::show_error(&error.to_string());
        std::process::exit(1);
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn main() {
    eprintln!("栖图桌面版支持 Windows、macOS 和 Linux。");
    std::process::exit(1);
}
