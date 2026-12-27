// SPDX-License-Identifier: AGPL-3.0-only
//! Display-only backgrounds. Keep decoded pixels, cached images and palettes untouched.
use super::*;
use crate::frame::Backdrop;
use gpui::{AnyElement, Canvas, DevicePixels, ObjectFit, RenderImage, Size, canvas, rgb};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ImageBackground {
    Default,
    Light,
    Dark,
    Checkerboard,
}

impl ImageBackground {
    pub(super) const ALL: [Self; 4] = [Self::Default, Self::Light, Self::Dark, Self::Checkerboard];

    pub(super) fn selected(prefs: &Preferences) -> Self {
        match prefs.image_background.as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            "checkerboard" => Self::Checkerboard,
            _ => Self::Default,
        }
    }

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Checkerboard => "checkerboard",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Default => "默认底色",
            Self::Light => "浅色底",
            Self::Dark => "深色底",
            Self::Checkerboard => "透明网格",
        }
    }

    pub(super) fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub(super) fn backdrop(self) -> Option<Backdrop> {
        match self {
            Self::Default => None,
            Self::Light => Some(Backdrop {
                base: 0xffffff,
                checker: None,
            }),
            Self::Dark => Some(Backdrop {
                base: 0x101114,
                checker: None,
            }),
            Self::Checkerboard => Some(Backdrop {
                base: 0xf4f4f4,
                checker: Some(0xbabcc0),
            }),
        }
    }

    pub(super) fn hint(self) -> String {
        format!("当前为{}，按 B 切换到{}", self.label(), self.next().label())
    }

    pub(super) fn thumbnail(
        self,
        image: &RenderImage,
        cover: bool,
        radius: f32,
    ) -> Option<Canvas<()>> {
        let background = self.backdrop()?;
        let native = image.size(0);
        Some(
            canvas(
                |_, _, _| (),
                move |area, (), w, _| {
                    let bounds = visible_image(area, native, cover);
                    background.paint(bounds, px(radius), w);
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

// Use the same fitted and clipped rectangle as GPUI's Img / Window::paint_image.
// Its source is the actual decoded thumbnail, which may differ from the catalog dimensions.
fn visible_image(area: Bounds<Pixels>, native: Size<DevicePixels>, cover: bool) -> Bounds<Pixels> {
    let fit = if cover {
        ObjectFit::Cover
    } else {
        ObjectFit::Contain
    };
    area.intersect(&fit.get_bounds(area, native))
}

impl Viewer {
    pub(super) fn preview_background(&self) -> Option<Backdrop> {
        ImageBackground::selected(&self.prefs).backdrop()
    }

    pub(super) fn cycle_background(&mut self, cx: &mut Context<Self>) {
        self.prefs.image_background = ImageBackground::selected(&self.prefs).next().key().into();
        self.persist(cx);
    }

    pub(super) fn preview_tip(
        &self,
        target: gpui::Stateful<gpui::Div>,
        hint: impl Into<gpui::SharedString>,
    ) -> gpui::Stateful<gpui::Div> {
        target.when(self.popup.is_none(), |d| {
            d.tooltip(shell::tip(preview::bars::INK, hint.into()))
        })
    }

    pub(super) fn background_tool(
        &self,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.annotations.idle() {
            return None;
        }
        let current = ImageBackground::selected(&self.prefs);
        let hint = current.hint();
        Some(
            self.button_base(
                "preview-background",
                "切换图片底色",
                cx,
                |s, _, _, cx| {
                    if s.preview && s.annotations.idle() {
                        s.cycle_background(cx);
                    }
                },
            )
            .aria_description(hint.clone())
            .aria_keyshortcuts("B")
            .when(self.popup.is_none(), |d| {
                d.tooltip(shell::tip(preview::bars::INK, hint))
            })
            .h(px(32.))
            .w(px(if compact { 32. } else { 92. }))
            .gap(px(6.))
            .bg(rgb(preview::bars::INK.bar))
            .hover(|d| d.bg(rgb(preview::bars::INK.hover)))
            .active(|d| d.bg(rgb(preview::bars::INK.active)))
            .child(icon("backdrop", 17., preview::bars::INK.ink))
            .when(!compact, |d| d.child(current.label()))
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backgrounds_cycle_once_and_leave_the_original_surface_unpainted_by_default() {
        let mut prefs = Preferences::default();
        let mut mode = ImageBackground::selected(&prefs);
        assert!(mode.backdrop().is_none());
        for expected in ImageBackground::ALL {
            assert_eq!(mode, expected);
            prefs.image_background = mode.key().into();
            assert_eq!(ImageBackground::selected(&prefs), mode);
            mode = mode.next();
        }
        assert_eq!(mode, ImageBackground::Default);
        assert_eq!(ImageBackground::Light.backdrop().unwrap().base, 0xffffff);
        assert!(ImageBackground::Dark.backdrop().unwrap().checker.is_none());
        let grid = ImageBackground::Checkerboard.backdrop().unwrap();
        assert_ne!(grid.base, grid.checker.unwrap());
    }

    #[test]
    fn thumbnail_background_excludes_letterboxing_and_cover_overflow() {
        let area = Bounds::new(point(px(13.), px(27.)), size(px(160.), px(120.)));
        let landscape = size(DevicePixels(256), DevicePixels(128));
        let portrait = size(DevicePixels(128), DevicePixels(256));
        assert_eq!(
            visible_image(area, landscape, false),
            Bounds::new(point(px(13.), px(47.)), size(px(160.), px(80.)))
        );
        assert_eq!(
            visible_image(area, portrait, false),
            Bounds::new(point(px(63.), px(27.)), size(px(60.), px(120.)))
        );
        for source in [landscape, portrait] {
            assert_eq!(visible_image(area, source, true), area);
        }
    }
}
