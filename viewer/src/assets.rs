// SPDX-License-Identifier: AGPL-3.0-only
//! Inline line icons. No filesystem or network asset resolution.
use gpui::{AssetSource, SharedString, prelude::*, px, rgb, svg};
use std::borrow::Cow;

include!("ui.generated.rs");

pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, name: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if name == "logo" {
            return Ok(Some(Cow::Borrowed(include_bytes!("logo.svg"))));
        }
        Ok(line_icon(name).map(Cow::Borrowed))
    }

    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn icon(name: &'static str, color: u32) -> impl IntoElement + use<> {
    svg().path(name).size(px(18.)).text_color(rgb(color))
}
