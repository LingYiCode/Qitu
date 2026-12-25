// SPDX-License-Identifier: AGPL-3.0-only
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
#[path = "manager/mod.rs"]
mod app;
#[cfg(windows)]
#[allow(dead_code)]
mod assets;
#[cfg(windows)]
mod frame;
#[cfg(any(windows, test))]
#[path = "manager/layout.rs"]
mod layout;
#[cfg(windows)]
mod media;

#[cfg(windows)]
fn main() {
    if let Err(error) = app::run() {
        app::show_error(&error.to_string());
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("栖图桌面版仅支持 Windows x64。");
    std::process::exit(1);
}
