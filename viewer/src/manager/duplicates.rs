// SPDX-License-Identifier: AGPL-3.0-only
//! Read-only matching over the whole active library. Discarding one of the
//! suggestions is a separate, explicit and undoable library edit.
use super::*;
use gpui::{Div, FontWeight, div, rgb};
use qitu_visual::{
    Visual,
    scan::{Scan, ScanRow},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Strict,
    Balanced,
    Loose,
}

pub(super) struct Report {
    pub level: Level,
    checked: usize,
    pairs: Vec<[usize; 2]>,
    position: usize,
}

impl Report {
    fn run(lib: &Library, level: Level, cancel: &AtomicBool) -> Option<Self> {
        let mut ids = Vec::with_capacity(lib.assets.len());
        let mut rows = Vec::with_capacity(lib.assets.len());
        for (id, item) in lib.assets.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if item.removed != 0 || matches!(item.ext.as_str(), "mp4" | "webm" | "mov" | "m4v") {
                continue;
            }
            let Some([l, a, b]) = item
                .colors
                .first()
                .and_then(|s| qitu_view::organizer::lab(s))
            else {
                continue;
            };
            let Ok(fingerprint) = u64::from_str_radix(&item.fingerprint, 16) else {
                continue;
            };
            ids.push(id);
            rows.push(ScanRow {
                visual: Visual {
                    fingerprint,
                    lightness: l.into(),
                    a: a.into(),
                    b: b.into(),
                },
                aspect: item.entry.width as f64 / item.entry.height.max(1) as f64,
            });
        }
        let pairs = matches(&rows, &ids, level, cancel)?;
        Some(Self {
            level,
            checked: rows.len(),
            pairs,
            position: 0,
        })
    }

    pub(super) fn current(&self) -> Option<[usize; 2]> {
        self.pairs.get(self.position).copied()
    }

    pub(super) fn step(&mut self, delta: isize) {
        self.position = self
            .position
            .saturating_add_signed(delta)
            .min(self.pairs.len().saturating_sub(1));
    }
}

fn matches(
    rows: &[ScanRow],
    ids: &[usize],
    level: Level,
    cancel: &AtomicBool,
) -> Option<Vec<[usize; 2]>> {
    // Fingerprint bit difference, dominant-color distance and relative aspect tolerance.
    let (bits, color, aspect) = match level {
        Level::Strict => (0, 2., 0.005),
        Level::Balanced => (2, 6., 0.015),
        Level::Loose => (3, 12., 0.04),
    };
    let mut scan = Scan::new(rows, bits, color, aspect);
    let mut pairs = Vec::new();
    for start in (0..rows.len()).step_by(256) {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let roots = scan.advance(rows, start + 256);
        for i in start..roots.len() {
            let other = roots[i] as usize;
            if other != i {
                pairs.push([ids[other], ids[i]]);
            }
        }
    }
    Some(pairs)
}

impl Viewer {
    pub(super) fn scan_duplicates(&mut self, level: Level, cx: &mut Context<Self>) {
        let Some(lib) = self.catalog.library.take() else {
            return;
        };
        self.peeking = false;
        self.notice = None;
        self.popup = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.work = Some(Work {
            title: "正在检查相似图片…",
            progress: None,
            cancel: Some(cancel.clone()),
        });
        let executor = cx.background_executor().clone();
        cx.spawn(async move |weak, cx| {
            let read = cancel.clone();
            let (lib, result) = executor
                .spawn(async move {
                    let result = Report::run(&lib, level, &read);
                    (lib, result)
                })
                .await;
            let _ = weak.update(cx, |s, cx| {
                s.catalog.library = Some(lib);
                s.work = None;
                if !cancel.load(Ordering::Relaxed) {
                    s.duplicates = result;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn review_key(&mut self, key: &str, ctrl: bool, cx: &mut Context<Self>) {
        let Some(report) = &mut self.duplicates else {
            return;
        };
        match key {
            "left" => report.step(-1),
            "right" => report.step(1),
            "escape" => self.duplicates = None,
            "c" | "space" | "enter" => {
                if let Some(ids) = report.current() {
                    self.compare_ids(ids, cx);
                }
            }
            "z" if ctrl => self.undo(cx),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn review(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let report = self.duplicates.as_ref().unwrap();
        let level = report.level;
        let count = report.pairs.len();
        let position = report.position;
        let checked = report.checked;
        let pair = report.current();
        let w = f32::from(window.viewport_size().width);
        let h = f32::from(window.viewport_size().height);
        let width = ((w - 76.) / 2.).max(100.);
        let height = (h - 235.).max(86.);
        let levels = [
            (Level::Strict, "严格"),
            (Level::Balanced, "均衡"),
            (Level::Loose, "宽松"),
        ];
        let controls = levels.map(|(v, text)| {
            self.button(text, text, cx, move |s, _, _, cx| s.scan_duplicates(v, cx))
                .h(px(28.))
                .w(px(58.))
                .when(level == v, |d| {
                    d.bg(rgb(t.active)).text_color(rgb(t.accent))
                })
                .child(text)
        });
        let header = div()
            .h(px(58.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(self.tool("close", "返回素材库", false, cx, |s, _, _| {
                s.duplicates = None
            }))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(18.))
                    .child("相似图查重"),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(rgb(t.muted))
                    .child(format!("已检查 {checked} 张 · {count} 对候选")),
            )
            .child(
                div()
                    .flex()
                    .bg(rgb(t.soft))
                    .p(px(3.))
                    .rounded(px(8.))
                    .children(controls),
            )
            .child(
                self.tool("undo", "撤销上一步", false, cx, |s, _, cx| s.undo(cx))
                    .opacity(if self.catalog.library().can_undo() {
                        1.
                    } else {
                        0.35
                    }),
            );
        let mut body=div().size_full().flex().flex_col().px(px(24.)).child(header)
            .child(div().text_color(rgb(t.muted)).text_size(px(12.)).mb(px(14.)).child("根据画面指纹、主色和宽高比列出候选。仅检查有分析数据的图片，不自动移除素材。"));
        if let Some(ids) = pair {
            self.images.prioritize(&ids);
            let panels = ids.map(|id| {
                let photo = self.thumbnail(id, width, height, false, window, cx);
                let item = self.catalog.asset(id);
                let title = item.entry.title.clone();
                let metadata = format!(
                    "{} × {}   ·   {}   ·   {}",
                    item.entry.width,
                    item.entry.height,
                    item.ext.to_ascii_uppercase(),
                    super::shell::bytes(item.size)
                );
                div()
                    .w(px(width))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        self.button(("compare", id), "查看对比", cx, move |s, _, _, cx| {
                            s.compare_ids(ids, cx)
                        })
                        .child(photo),
                    )
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_color(rgb(t.muted))
                                    .text_size(px(12.))
                                    .child(metadata),
                            )
                            .child(
                                self.button(
                                    ("discard", id),
                                    "移入回收站",
                                    cx,
                                    move |s, e, _, cx| {
                                        if e.click_count() == 1 {
                                            s.edit_ids(vec![id], Edit::Trash(true), cx);
                                        }
                                    },
                                )
                                .h(px(30.))
                                .px(px(9.))
                                .gap(px(5.))
                                .text_color(rgb(t.red))
                                .bg(rgb(t.soft))
                                .child(icon("trash", 15., t.red))
                                .child("移入回收站"),
                            ),
                    )
            });
            body = body
                .child(div().flex_1().flex().gap(px(28.)).children(panels))
                .child(
                    div()
                        .h(px(64.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(15.))
                        .child(self.tool("previous", "上一对", false, cx, |s, _, cx| {
                            s.review_key("left", false, cx)
                        }))
                        .child(format!("{} / {count}", position + 1))
                        .child(self.tool("next", "下一对", false, cx, |s, _, cx| {
                            s.review_key("right", false, cx)
                        }))
                        .child(
                            self.button("compare-now", "并排对比", cx, move |s, _, _, cx| {
                                s.compare_ids(ids, cx)
                            })
                            .bg(rgb(t.primary))
                            .text_color(rgb(0xffffff))
                            .px(px(13.))
                            .h(px(32.))
                            .child("并排对比   C"),
                        ),
                );
        } else {
            body = body.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .gap(px(12.))
                    .child(icon("done", 40., t.green))
                    .child("当前范围没有相似图片")
                    .child(
                        div()
                            .text_color(rgb(t.muted))
                            .child("可以切换匹配精度，或按 Esc 返回素材库。"),
                    ),
            );
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_returns_asset_ids_without_crossing_a_cancelled_chunk() {
        let baseline = ScanRow {
            visual: Visual {
                lightness: 56.,
                ..Visual::default()
            },
            aspect: 1.,
        };
        let mut rows = vec![baseline; 4];
        rows[1].visual.fingerprint = 3;
        rows[2].visual.fingerprint = 7;
        rows[3].aspect = 1.25;
        let ids = [98, 2, 68, 40];
        let cancel = AtomicBool::new(false);
        assert!(
            matches(&rows, &ids, Level::Strict, &cancel)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            matches(&rows, &ids, Level::Balanced, &cancel).unwrap(),
            vec![[98, 2]]
        );
        assert_eq!(
            matches(&rows, &ids, Level::Loose, &cancel).unwrap(),
            vec![[98, 2], [98, 68]]
        );
        cancel.store(true, Ordering::Relaxed);
        assert!(matches(&rows, &ids, Level::Loose, &cancel).is_none());
    }
}
