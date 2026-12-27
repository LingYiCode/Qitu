// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

impl Viewer {
    pub(super) fn toggle_preview_screen(&mut self, window: &mut Window) {
        if self.annotations.screen_locked() {
            return;
        }
        self.drag = None;
        window.toggle_fullscreen();
    }

    pub(super) fn preview_chrome(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> preview::Chrome {
        let fullscreen = window.is_fullscreen();
        let immersive = fullscreen
            && !self.annotations.needs_tool_space(
                self.catalog
                    .current()
                    .is_some_and(|id| !self.catalog.asset(id).marks.is_empty()),
            );
        let (symbol, action, hint) = if fullscreen {
            ("exit-fullscreen", "退出全屏", "退出全屏    F5")
        } else {
            ("fullscreen", "进入全屏", "进入全屏    F5")
        };
        let disabled = self
            .annotations
            .screen_locked()
            .then_some("请先完成或取消标注");
        let toggle = self
            .preview_button("preview-fullscreen", action, "F5", hint, disabled)
            .aria_toggled(fullscreen.into())
            .child(icon(symbol, 18., preview::bars::INK.ink))
            .when(disabled.is_none(), |d| {
                d.on_click(cx.listener(move |s, _, window, cx| {
                    cx.stop_propagation();
                    if s.preview && window.is_fullscreen() == fullscreen {
                        s.toggle_preview_screen(window);
                    }
                }))
            });
        preview::Chrome {
            toggle: Some(toggle.into_any_element()),
            fullscreen,
            immersive,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_fullscreen_button_leaves_the_zoom_cluster_centered() {
        for width in 720..=1600 {
            let space = width as f32 - 2. * preview::bars::PAD;
            let slot = (space - 224.) / 2. - preview::bars::GAP;
            let tool = if preview::bars::compact(space) {
                32.
            } else {
                92.
            };
            let with_marks = 32. + 4. + 64. + 5. + tool + 4. + tool + 4. + 32.;
            let plain = 32. + 4. + 92. + 4. + tool + 4. + 32.;
            assert!(with_marks <= slot && plain <= slot);
        }
    }
}
