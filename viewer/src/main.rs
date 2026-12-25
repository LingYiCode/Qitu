// SPDX-License-Identifier: AGPL-3.0-only
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod assets;
#[cfg(windows)]
mod frame;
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
    eprintln!("栖图速览仅支持 Windows x64。");
    std::process::exit(1);
}
