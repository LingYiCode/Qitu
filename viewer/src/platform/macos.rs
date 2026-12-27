// SPDX-License-Identifier: AGPL-3.0-only
use gpui::{Application, Window};
use std::rc::Rc;

pub const UI_FONT: &str = "PingFang SC";

pub fn application() -> anyhow::Result<Application> {
    Ok(Application::with_platform(Rc::new(
        gpui_platform_macos::MacPlatform::new(false),
    )))
}

pub fn show_error(app: &str, error: &str) {
    eprintln!("无法启动{app}。{error}");
}

pub fn appearance(_: &Window, _: bool) {
    // AppKit draws the standard title bar and traffic lights.
}
