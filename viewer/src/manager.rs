// SPDX-License-Identifier: AGPL-3.0-only
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "linux"))]
#[path = "manager/mod.rs"]
mod app;
#[cfg(any(windows, target_os = "linux"))]
#[allow(dead_code)]
mod assets;
#[cfg(any(windows, target_os = "linux"))]
mod frame;
#[cfg(any(windows, target_os = "linux", test))]
#[path = "manager/layout.rs"]
mod layout;
#[cfg(any(windows, target_os = "linux"))]
mod media;
#[cfg(any(windows, target_os = "linux"))]
mod platform;

#[cfg(any(windows, target_os = "linux"))]
fn main() {
    if let Err(error) = app::run() {
        app::show_error(&error.to_string());
        std::process::exit(1);
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("栖图桌面版支持 Windows 和 Linux。");
    std::process::exit(1);
}
