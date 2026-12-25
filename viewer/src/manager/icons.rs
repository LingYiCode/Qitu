// SPDX-License-Identifier: AGPL-3.0-only
//! Original line symbols on a shared 24 px grid. The viewer supplies the common icons.
use gpui::{AssetSource, SharedString, Svg, prelude::*, px, rgb, svg};
use std::borrow::Cow;

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, name: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let path = match name {
            "library" => "M3 5v14m4-16v18m4-16v14m3-14 4-1 4 14-4 1z",
            "recent" => "M22 12a10 10 0 11-20 0 10 10 0 0120 0M12 6v6l4 2",
            "archive" => "M2 4h20v5H2zM4 9v11h16V9M10 13h4",
            "tag" => "M10 3 6 21M18 3l-4 18M4 9h17M3 15h17",
            "find" => {
                "M8 3H5a2 2 0 00-2 2v3m13-5h3a2 2 0 012 2v3M3 16v3a2 2 0 002 2h3m13-5v3a2 2 0 01-2 2h-3M15 11.5a3.5 3.5 0 11-7 0 3.5 3.5 0 017 0M14 14l3 3"
            }
            "trash" => "M3 6h18m-12 0V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7",
            "folder-line" => {
                "M2 6a2 2 0 012-2h5l3 3h8a2 2 0 012 2v10a1 1 0 01-1 1H3a1 1 0 01-1-1zM2 10h20"
            }
            "quick" => {
                "M9 19H4a2 2 0 01-2-2V6a2 2 0 012-2h5l3 3h8a2 2 0 012 2v3m-3 5a4 4 0 11-8 0 4 4 0 018 0m-1 3 3 3"
            }
            "smart" => {
                "M14 2l2 5 5 2-5 2-2 5-2-5-5-2 5-2zm-8 11 1.5 3.5L11 18l-3.5 1.5L6 23l-1.5-3.5L1 18l3.5-1.5z"
            }
            "sort" => "M6 4v16M2 8l4-4 4 4m8 12V4m-4 12 4 4 4-4",
            "asc" => "M12 4v16M5 11l7-7 7 7",
            "desc" => "M12 4v16m-7-7 7 7 7-7",
            "down" => "M5 9l7 7 7-7",
            "up" => "M5 15l7-7 7 7",
            "switch" => "M7 9l5-5 5 5M7 15l5 5 5-5",
            "check" => "M4 12l5 5L20 6",
            "done" => "M22 12a10 10 0 11-20 0 10 10 0 0120 0M7 12l3 3 7-7",
            "star" | "rated" => {
                "M12 2l3.1 6.2 6.9 1-5 4.9 1.2 6.9-6.2-3.3L5.8 21 7 14.1 2 9.2l6.9-1z"
            }
            "keyboard" => {
                "M2 5h20v14H2zM6 9h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M6 12h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M9 15h6"
            }
            "sun" => {
                "M17 12a5 5 0 11-10 0 5 5 0 0110 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"
            }
            "moon" => "M11 2a10 10 0 1011 12A9 9 0 0111 2",
            "search" => "M18 10a8 8 0 11-16 0 8 8 0 0116 0m-2 6 6 6",
            "left-panel" => "M3 3h18v18H3zM10 3v18",
            "right-panel" => "M3 3h18v18H3zM14 3v18",
            "masonry" => "M3 3h18v18H3zM9 3v18m6-18v18",
            "list" => "M4 5h.1M4 12h.1M4 19h.1M9 5h12M9 12h12M9 19h12",
            "justified" => "M3 3h18v18H3zM3 10h18M9 10v11",
            "filter" => "M3 5h5m4 0h9M3 12h11m4 0h3M3 19h4m4 0h10M8 2v6m8 1v6m-7 1v6",
            "bars" => "M3 6h18M6 12h12m-9 6h6",
            "download" => "M12 3v12m-5-5 5 5 5-5M3 15v6h18v-6",
            "undo" => "M8 4l-6 6 6 6M2 10h13a6 6 0 016 6v3",
            "edit" => "M4 15 16 3l5 5L9 20l-6 1 1-6zM13 6l5 5",
            "more" => "M4 12h.1M12 12h.1M20 12h.1",
            "copy" => "M9 9h12v12H9zM15 6V3H3v12h3",
            "info" => "M22 12a10 10 0 11-20 0 10 10 0 0120 0M12 11v6m0-10v.1",
            "palette" => {
                "M22 10c0 5-7 1-7 5 0 2 3 7-3 7a10 10 0 110-20c6 0 10 4 10 8M7 14h.1M8 9h.1M12 6h.1M16 8h.1"
            }
            _ => return crate::assets::Assets.load(name),
        };
        let weight = if name == "rated" { 2.6 } else { 1.75 };
        Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="{path}" stroke="black" stroke-width="{weight}" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>"#).into_bytes())))
    }

    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .flex_none()
        .text_color(rgb(color))
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: u32,
    pub bar: u32,
    pub soft: u32,
    pub hover: u32,
    pub line: u32,
    pub edge: u32,
    pub ink: u32,
    pub muted: u32,
    pub primary: u32,
    pub accent: u32,
    pub active: u32,
    pub red: u32,
    pub gold: u32,
    pub green: u32,
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: 0x191c24,
                bar: 0x13161d,
                soft: 0x232833,
                hover: 0x2b3140,
                line: 0x2e3544,
                edge: 0x3e4758,
                ink: 0xf0f3fa,
                muted: 0xaab7d1,
                primary: 0x6064e1,
                accent: 0xb6baff,
                active: 0x2b3158,
                red: 0xff7987,
                gold: 0xffbf44,
                green: 0x34d699,
            }
        } else {
            Self {
                bg: 0xffffff,
                bar: 0xf7f8fc,
                soft: 0xf1f3f8,
                hover: 0xe9edf5,
                line: 0xe2e6ef,
                edge: 0xd5dae7,
                ink: 0x192136,
                muted: 0x64718c,
                primary: 0x5356da,
                accent: 0x4246c5,
                active: 0xe6eaff,
                red: 0xd83f50,
                gold: 0xce7907,
                green: 0x05966e,
            }
        }
    }
}
