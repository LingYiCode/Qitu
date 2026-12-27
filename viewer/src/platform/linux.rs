// SPDX-License-Identifier: AGPL-3.0-only
use gpui::{Application, GraphicalEnvironment, Window, WindowingModes};

pub const UI_FONT: &str = "Noto Sans CJK SC";

pub fn application() -> anyhow::Result<Application> {
    // GPUI otherwise accepts a headless session and leaves an invisible app running.
    let environment = GraphicalEnvironment::detect();
    anyhow::ensure!(
        environment.wayland_display.is_some_and(|s| !s.is_empty())
            || environment.x11_display.is_some_and(|s| !s.is_empty()),
        "请在 Wayland 或 X11 桌面会话中启动。"
    );
    let platform =
        gpui_platform_linux::linux_platform(WindowingModes::WAYLAND | WindowingModes::X11);
    Ok(Application::with_platform(platform))
}

pub fn show_error(app: &str, error: &str) {
    eprintln!("无法启动{app}。{error}");
}

pub fn appearance(_: &Window, _: bool) {
    // Server decorations belong to the compositor.
}
