// SPDX-License-Identifier: AGPL-3.0-only
//! Preview the same gallery layout with a handful of prebuilt sample thumbnails.
use super::*;
use crate::layout::{LIST_PHOTO, LayoutOptions};
use gpui::{Div, ImageFormat, ObjectFit, div, img, rgb, rgba};

pub(super) struct Sample {
    pub image: Arc<Image>,
    aspect: f32,
    colors: Vec<u32>,
    rated: bool,
}

pub(super) fn samples(cx: &mut App) -> Vec<Sample> {
    // No paths from the current library enter this window. GPUI decodes on
    // the background executor and releases its claims when the window closes.
    // Include only thumbnails so this module never embeds a second copy of the originals.
    macro_rules! thumbnails {
        ($($index:literal),+) => {
            [$(&include_bytes!(concat!(env!("OUT_DIR"), "/", $index, ".webp"))[..]),+]
        };
    }
    let data = thumbnails!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11);
    let index: serde_json::Value = serde_json::from_slice(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/sample-index.json"
    )))
    .expect("built-in sample index");
    data.into_iter()
        .enumerate()
        .map(|(i, bytes)| {
            let asset = &index["change"]["put"][i];
            let image = Arc::new(Image::from_bytes(ImageFormat::Webp, bytes.to_vec()));
            image.claim_asset(cx);
            Sample {
                image,
                aspect: asset["width"].as_f64().unwrap_or(1.) as f32
                    / asset["height"].as_f64().unwrap_or(1.) as f32,
                colors: asset["colors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| u32::from_str_radix(v.as_str()?.strip_prefix('#')?, 16).ok())
                    .collect(),
                rated: asset["rating"].as_u64().unwrap_or(0) > 0,
            }
        })
        .collect()
}

fn line(width: f32, color: u32) -> Div {
    div().w(px(width)).h(px(3.)).rounded(px(2.)).bg(rgb(color))
}

fn strip(sample: &Sample, width: f32) -> Div {
    div()
        .flex()
        .w(px(width))
        .h(px(4.))
        .overflow_hidden()
        .rounded(px(1.))
        .children(
            sample
                .colors
                .iter()
                .map(|&c| div().flex_1().h_full().bg(rgb(c))),
        )
}

fn image(sample: &Sample, width: f32, height: f32) -> impl IntoElement + use<> {
    img(sample.image.clone())
        .flex_none()
        .w(px(width))
        .h(px(height))
        .aspect_ratio(width / height.max(1.))
        .object_fit(ObjectFit::Cover)
        .rounded(px(3.))
}

impl Settings {
    fn gallery_preview(&self, width: f32, height: f32, t: Theme) -> Div {
        let p = &self.prefs;
        let mode = View::parse(&p.layout);
        let options = LayoutOptions {
            mode,
            density: p.zoom as f32,
            gap: p.gap as f32,
            captions: p.captions,
            palette: p.show_palette,
        };
        let scale = (width / 860.).clamp(0.22, 0.48);
        let layout = Layout::build(36, width / scale, options, |i| {
            self.samples[i % self.samples.len()].aspect
        });
        let mut body = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .bg(rgb(t.bg));
        for (index, tile) in layout.tiles.iter().enumerate() {
            let y = tile.y * scale;
            if y >= height {
                break;
            }
            let sample = &self.samples[index % self.samples.len()];
            let list = mode == View::List;
            let w = if list { LIST_PHOTO } else { tile.w } * scale;
            let h = if list {
                LIST_PHOTO
            } else {
                tile.h - layout.caption
            } * scale;
            let mut item = div()
                .absolute()
                .flex()
                .flex_col()
                .top(px(y))
                .left(px(tile.x * scale))
                .w(px(tile.w * scale))
                .h(px(tile.h * scale))
                .overflow_hidden()
                .child(image(sample, w, h));
            let palette = if p.show_palette {
                crate::layout::PALETTE * scale
            } else {
                0.
            };
            let text_y = if list { h * 0.28 } else { h + palette + 2. };
            let text_x = if list { w + 6. } else { 0. };
            if p.show_ratings && sample.rated && h >= 16. {
                let badge = !list && !p.captions;
                let edge = if badge {
                    13.
                } else {
                    (22. * scale).clamp(7., 10.)
                };
                let top = if list {
                    (h - edge) * 0.5
                } else if badge {
                    h - edge - 2.
                } else {
                    h + palette + 1.
                };
                item = item.child(
                    div()
                        .absolute()
                        .right(px(2.))
                        .top(px(top))
                        .size(px(edge))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(badge, |d| d.bg(rgba(0x191b20c0)).rounded(px(3.)))
                        .child(icon(
                            "rated",
                            if badge { 9. } else { edge },
                            if badge { 0xffd376 } else { t.gold },
                        )),
                );
            }
            if p.show_palette {
                item = item.child(
                    strip(sample, if list { width * 0.42 } else { w })
                        .absolute()
                        .top(px(if list { h * 0.86 } else { h + 1. }))
                        .left(px(text_x))
                        .h(px((palette - 1.).max(1.))),
                );
            }
            if list || p.captions {
                let text_w = if list { width * 0.36 } else { w * 0.58 };
                item = item.child(
                    div()
                        .absolute()
                        .top(px(text_y))
                        .left(px(text_x))
                        .child(line(text_w, t.edge))
                        .when(p.captions && scale > 0.32, |d| {
                            d.child(line(text_w * 0.75, t.line).mt(px(3.)))
                        }),
                );
            }
            body = body.child(item);
        }
        body
    }

    pub(super) fn gallery_sample(&self, width: f32, height: f32) -> Div {
        let t = Theme::new(self.prefs.dark);
        div()
            .w_full()
            .p(px(6.))
            .rounded(px(6.))
            .overflow_hidden()
            .bg(rgb(t.bg))
            .border_1()
            .border_color(rgb(t.line))
            .child(self.gallery_preview(width - 14., height - 12., t))
    }

    pub(super) fn theme_preview(&self, mode: ThemeMode, width: f32, max_height: f32) -> Div {
        let sample = self.workspace_preview(mode != ThemeMode::Light, width, max_height);
        if mode != ThemeMode::System {
            return sample;
        }
        // Align both halves to the same workspace. Showing the two palettes
        // makes System distinct even when the desktop matches a fixed theme.
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .child(sample)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(px(width * 0.5))
                    .overflow_hidden()
                    .child(
                        div()
                            .absolute()
                            .right_0()
                            .child(self.workspace_preview(false, width, max_height)),
                    ),
            )
    }

    pub(super) fn workspace_preview(&self, dark: bool, width: f32, max_height: f32) -> Div {
        let t = Theme::new(dark);
        let p = &self.prefs;
        let height = (width * 0.4).clamp(52., 152.).min(max_height);
        let left = self.sidebar_visible();
        let right = p.details && !p.panels_hidden;
        let side = (width * 0.2).min(86.);
        let center =
            (width - if left { side } else { 0. } - if right { side } else { 0. } - 14.).max(32.);
        let mut body = div()
            .flex()
            .w_full()
            .h(px(height))
            .bg(rgb(t.bg))
            .overflow_hidden();
        if left {
            let mut nav = div()
                .flex_none()
                .w(px(side))
                .h_full()
                .bg(rgb(t.bar))
                .py(px(5.));
            for i in 0..5 {
                nav = nav.child(
                    div()
                        .h(px(height / 7.))
                        .px(px(4.))
                        .when(i == 0, |d| d.bg(rgb(t.active)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(line(side * 0.48, if i == 0 { t.accent } else { t.edge }))
                        .when(p.show_counts, |d| d.child(line(3., t.muted))),
                );
            }
            body = body.child(nav);
        }
        body = body.child(
            div()
                .flex_1()
                .min_w_0()
                .p(px(6.))
                .child(self.gallery_preview(center, height - 12., t)),
        );
        if right {
            let w = (side - 10.).max(8.);
            body = body.child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .w(px(side))
                    .h_full()
                    .bg(rgb(t.bar))
                    .p(px(5.))
                    .gap(px(6.))
                    .child(image(&self.samples[0], w, w * 0.75))
                    .child(line(w * 0.7, t.muted))
                    .child(strip(&self.samples[0], w))
                    .child(line(w * 0.85, t.edge)),
            );
        }
        div()
            .w(px(width))
            .flex_none()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(rgb(t.bg))
            .border_1()
            .border_color(rgb(t.line))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .px(px(6.))
                    .h(px(16.))
                    .items_center()
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .child(icon("logo", 10., t.accent))
                    .child(line(width * 0.35, t.soft))
                    .child(div().flex_1())
                    .child(line(16., t.primary)),
            )
            .child(body)
    }
}
