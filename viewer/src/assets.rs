// SPDX-License-Identifier: AGPL-3.0-only
//! Inline line icons. No filesystem or network asset resolution.
use gpui::{AssetSource, SharedString, prelude::*, px, rgb, svg};
use std::borrow::Cow;

pub const ACCENT: u32 = 0x565ce5;
pub const DARK: u32 = 0x222733;
pub const MUTED: u32 = 0x646c81;
pub const SOFT: u32 = 0xedeeff;
pub const BORDER: u32 = 0xe7e8ee;
pub const LIKED: u32 = 0xd83460;

pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, name: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let shape = match name {
            "grid" => "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
            "heart" => "M12 21C9 18 2 14 2 8a5 5 0 0110-1 5 5 0 0110 1c0 6-7 10-10 13Z",
            "picture" => "M3 4h18v16H3z M3 17l6-6 5 5 3-3 4 4M16 8a1 1 0 11-2 0 1 1 0 012 0",
            "close" => "M5 5l14 14M19 5L5 19",
            "logo" => return Ok(Some(Cow::Borrowed(include_bytes!("logo.svg")))),
            "help" => "M22 12a10 10 0 11-20 0 10 10 0 0120 0 M9 9a3 3 0 116 0c0 3-3 2-3 5m0 3v.01",
            "folder" => "M2 5h8l2 3h10v11H2z",
            "smaller" => "M5 12h14",
            "larger" => "M5 12h14M12 5v14",
            "refresh" => "M21 10a9 9 0 10-1 7M21 4v6h-6",
            "previous" => "M15 5l-7 7 7 7",
            "next" => "M9 5l7 7-7 7",
            "fit" => "M3 9V4h5m8 0h5v5m0 6v5h-5M8 20H3v-5M8 9h8v6H8z",
            "lock" => "M5 10h14v11H5zM8 10V7a4 4 0 118 0v3M12 14v3",
            _ => return Ok(None),
        };
        Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{shape}" stroke="black" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>"#).into_bytes())))
    }
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn icon(name: &'static str, color: u32) -> impl IntoElement + use<> {
    svg().path(name).size(px(18.)).text_color(rgb(color))
}
