// SPDX-License-Identifier: AGPL-3.0-only
//! OS integration for both native applications. Window contents are shared.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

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
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
        fn MessageBoxW(hwnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
    }

    pub fn motion_allowed() -> bool {
        let mut value = 0;
        // SPI_GETCLIENTAREAANIMATION writes a Win32 BOOL. Fail closed.
        unsafe { SystemParametersInfoW(0x1042, 0, &mut value, 0) != 0 && value != 0 }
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
