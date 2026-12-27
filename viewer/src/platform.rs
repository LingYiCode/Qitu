// SPDX-License-Identifier: AGPL-3.0-only
//! OS integration for both native applications. Window contents are shared.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::rc::Rc;

    pub const UI_FONT: &str = "Microsoft YaHei UI";

    pub fn application() -> anyhow::Result<gpui::Application> {
        let platform = Rc::new(gpui_platform_windows::WindowsPlatform::new(false)?);
        Ok(gpui::Application::with_platform(platform))
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsIconic(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, how: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            after: isize,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
        fn MessageBoxW(hwnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
    }

    #[allow(dead_code)] // Only the manager opens reference windows.
    pub fn activate_reference(window: &gpui::Window) {
        // GPUI 0.3 activates a Win32 window by synthesizing an Alt key press.
        // A user command in our own foreground process can request focus directly.
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(win) = handle.as_raw()
        {
            const SW_RESTORE: i32 = 9;
            let hwnd = win.hwnd.get();
            // SAFETY: Only the live, borrowed reference HWND is targeted.
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
        }
    }

    #[allow(dead_code)] // Only the manager opens reference windows.
    pub fn set_topmost(window: &gpui::Window, pinned: bool) -> bool {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return false;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return false;
        };
        const HWND_TOPMOST: isize = -1;
        const HWND_NOTOPMOST: isize = -2;
        // SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOOWNERZORDER
        const FLAGS: u32 = 0x0001 | 0x0002 | 0x0010 | 0x0200;
        let after = if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // SAFETY: The borrowed native HWND belongs to this live reference window.
        unsafe { SetWindowPos(win.hwnd.get(), after, 0, 0, 0, 0, FLAGS) != 0 }
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, data: *const i32, len: u32) -> i32;
    }

    pub fn appearance(window: &gpui::Window, dark: bool) {
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(win) = handle.as_raw()
        {
            // DWMWA_USE_IMMERSIVE_DARK_MODE is optional on older versions of Windows.
            unsafe {
                DwmSetWindowAttribute(win.hwnd.get(), 20, &i32::from(dark), 4);
            }
        }
    }

    pub fn show_error(app: &str, error: &str) {
        let message = format!("无法启动{app}，请检查显卡驱动和 Direct3D 11 支持。\n{error}\0")
            .encode_utf16()
            .collect::<Vec<_>>();
        let title = format!("{app}\0").encode_utf16().collect::<Vec<_>>();
        // Both strings stay valid until the native dialog closes.
        unsafe {
            MessageBoxW(0, message.as_ptr(), title.as_ptr(), 0x10);
        }
    }
}
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod chrome;
#[cfg(target_os = "linux")]
pub use chrome::decorate;

pub fn title_height(window: &gpui::Window) -> f32 {
    if cfg!(target_os = "linux")
        && !window.is_fullscreen()
        && matches!(
            window.window_decorations(),
            gpui::Decorations::Client { .. }
        )
    {
        34.
    } else {
        0.
    }
}

pub fn content_height(window: &gpui::Window) -> f32 {
    (f32::from(window.viewport_size().height) - title_height(window)).max(1.)
}

// GPUI does not infer AccessKit's disabled flag from a missing click handler.
pub(crate) fn aria_disabled<T: gpui::StatefulInteractiveElement>(control: T) -> T {
    control.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
}
