// SPDX-License-Identifier: AGPL-3.0-only
pub use crate::assets::{Assets as Icons, workspace::Theme};
use gpui::{Svg, prelude::*, px, rgb, svg};

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .flex_none()
        .text_color(rgb(color))
}
