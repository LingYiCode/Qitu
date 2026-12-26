// SPDX-License-Identifier: AGPL-3.0-only
use ashpd::desktop::settings::{ReducedMotion, Settings};
use futures_lite::StreamExt;
use gpui::{Application, Context, GraphicalEnvironment, Window, WindowingModes};
use std::sync::atomic::{AtomicBool, Ordering};

pub const UI_FONT: &str = "Noto Sans CJK SC";
static ANIMATIONS: AtomicBool = AtomicBool::new(true);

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

pub fn motion_allowed() -> bool {
    ANIMATIONS.load(Ordering::Relaxed)
}

// Use GPUI's existing D-Bus portal stack. Never wait for D-Bus on the UI
// thread, and keep the manual setting usable on minimal desktops.
pub fn observe_motion<V: 'static>(cx: &mut Context<V>, change: fn(&mut V)) {
    cx.spawn(async move |weak, cx| {
        let Ok(settings) = Settings::new().await else {
            return;
        };
        let mut changes = settings.receive_setting_changed().await.ok();
        loop {
            let enabled = match settings.reduced_motion().await {
                Ok(value) => value != ReducedMotion::ReducedMotion,
                Err(_) => settings
                    .read::<bool>("org.gnome.desktop.interface", "enable-animations")
                    .await
                    .unwrap_or(true),
            };
            if ANIMATIONS.swap(enabled, Ordering::Relaxed) != enabled
                && weak
                    .update(cx, |view, cx| {
                        change(view);
                        cx.notify();
                    })
                    .is_err()
            {
                return;
            }
            let Some(events) = &mut changes else { return };
            loop {
                let Some(next) = events.next().await else {
                    return;
                };
                if matches!(next.key(), "reduced-motion" | "enable-animations") {
                    break;
                }
            }
        }
    })
    .detach();
}
