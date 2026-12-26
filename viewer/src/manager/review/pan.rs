// SPDX-License-Identifier: AGPL-3.0-only
//! Coordinates in the comparison surface always belong to the original decode slots.
use gpui::{Bounds, Point, Size, point, size};

struct Drag {
    image: usize,
    last: Point<f32>,
    independent: bool,
}

pub(super) struct Pan {
    pub scale: f32,
    sources: [Size<f32>; 2],
    pane: Size<f32>,
    // Signed fractions of the displayed image, independent of resolution,
    // window size, and which side currently shows this image.
    shift: [Point<f32>; 2],
    drag: Option<Drag>,
}

impl Pan {
    pub fn new(sources: [Size<f32>; 2]) -> Self {
        Self {
            scale: 1.,
            sources: sources.map(|s| size(s.width.max(1.), s.height.max(1.))),
            pane: size(1., 1.),
            shift: [Point::default(); 2],
            drag: None,
        }
    }

    pub fn resize(&mut self, pane: Size<f32>) {
        let pane = size(pane.width.max(1.), pane.height.max(1.));
        if self.pane != pane {
            self.pane = pane;
            self.end();
            self.translate(Point::default(), None);
        }
    }

    fn extent(&self, i: usize) -> Size<f32> {
        let src = self.sources[i];
        let fit = (self.pane.width / src.width).min(self.pane.height / src.height);
        // A panorama may fit to less than a single logical pixel on one axis.
        let axis = |span: f32, pane: f32| ((span * fit).min(pane) * self.scale).max(1.);
        size(
            axis(src.width, self.pane.width),
            axis(src.height, self.pane.height),
        )
    }

    pub fn bounds(&self, i: usize) -> Bounds<f32> {
        let span = self.extent(i);
        let axis = |pane: f32, image: f32, shift: f32| {
            let gap = pane - image;
            if gap >= 0. {
                gap / 2.
            } else {
                (gap / 2. + shift * image).clamp(gap, 0.)
            }
        };
        Bounds::new(
            point(
                axis(self.pane.width, span.width, self.shift[i].x),
                axis(self.pane.height, span.height, self.shift[i].y),
            ),
            span,
        )
    }

    fn translate(&mut self, delta: Point<f32>, only: Option<usize>) -> bool {
        let limit = |pane: f32, image: f32| (0.5 - 0.5 * pane / image).max(0.);
        let old = self.shift;
        for i in 0..2 {
            if only.is_some_and(|image| image != i) {
                continue;
            }
            let span = self.extent(i);
            let x = limit(self.pane.width, span.width);
            let y = limit(self.pane.height, span.height);
            self.shift[i].x = (self.shift[i].x + delta.x).clamp(-x, x);
            self.shift[i].y = (self.shift[i].y + delta.y).clamp(-y, y);
        }
        self.shift != old
    }

    pub fn zoom(&mut self, scale: f32, cursor: Option<(usize, Point<f32>)>) -> bool {
        if self.scale == scale || !scale.is_finite() || scale <= 0. {
            return false;
        }
        // Preserve the point under the cursor on the active photo. Apply the
        // same fractional change to its peer, preserving independent alignment.
        let mut delta = Point::default();
        if let Some((i, p)) = cursor
            && let image = self.bounds(i)
            && image.contains(&p)
        {
            let factor = self.scale / scale - 1.;
            delta = point(
                (p.x - self.pane.width / 2.) / image.size.width * factor,
                (p.y - self.pane.height / 2.) / image.size.height * factor,
            );
        }
        self.scale = scale;
        self.translate(delta, None);
        if scale <= 1. {
            self.end();
        }
        true
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn begin(&mut self, image: usize, last: Point<f32>, independent: bool) -> bool {
        if self.scale <= 1. || !last.x.is_finite() || !last.y.is_finite() {
            return false;
        }
        self.drag = Some(Drag {
            image,
            last,
            independent,
        });
        true
    }

    pub fn drag_to(&mut self, p: Point<f32>) -> bool {
        let Some(drag) = &mut self.drag else {
            return false;
        };
        if p == drag.last || !p.x.is_finite() || !p.y.is_finite() {
            return false;
        }
        // Consume travel even when clamped: reversing at an edge must immediately move.
        let previous = std::mem::replace(&mut drag.last, p);
        let i = drag.image;
        let only = drag.independent.then_some(i);
        let source = self.extent(i);
        let other = self.extent(1 - i);
        // Where only the companion overflows, pan it in pointer pixels rather
        // than amplifying tiny moves by the short side of a panorama.
        let axis = |delta: f32, pane: f32, image: f32, peer: f32| {
            if image > pane {
                delta / image
            } else if peer > pane {
                delta / peer
            } else {
                0.
            }
        };
        self.translate(
            point(
                axis(p.x - previous.x, self.pane.width, source.width, other.width),
                axis(
                    p.y - previous.y,
                    self.pane.height,
                    source.height,
                    other.height,
                ),
            ),
            only,
        )
    }

    pub fn end(&mut self) -> bool {
        self.drag.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photos() -> Pan {
        let mut view = Pan::new([size(800., 400.), size(400., 800.)]);
        view.resize(size(320., 200.));
        view
    }

    fn near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }

    #[test]
    fn wheel_holds_the_image_point_under_the_mouse_on_either_side() {
        for (image, cursor) in [(0, point(87., 43.)), (1, point(142., 130.))] {
            let mut view = photos();
            view.zoom(4., None);
            let old = view.bounds(image);
            let uv = point(
                (cursor.x - old.origin.x) / old.size.width,
                (cursor.y - old.origin.y) / old.size.height,
            );
            view.zoom(5., Some((image, cursor)));
            let new = view.bounds(image);
            near(new.origin.x + uv.x * new.size.width, cursor.x);
            near(new.origin.y + uv.y * new.size.height, cursor.y);
            // Same composition, different aspect ratios. Retain the same image
            // fraction in the companion view wherever neither edge is clamped.
            let peer = view.bounds(1 - image);
            near(
                (160. - peer.origin.x) / peer.size.width,
                (160. - new.origin.x) / new.size.width,
            );
            near(
                (100. - peer.origin.y) / peer.size.height,
                (100. - new.origin.y) / new.size.height,
            );
        }
    }

    #[test]
    fn wheel_in_a_letterbox_falls_back_to_center_and_fit_clears_all_offsets() {
        let mut view = photos();
        view.zoom(2., Some((1, point(36., 65.))));
        assert_eq!(view.bounds(0).origin, point(-160., -60.));
        assert_eq!(view.bounds(1).origin, point(60., -100.));
        view.begin(0, point(100., 100.), false);
        view.drag_to(point(150., 140.));
        view.zoom(1., None);
        assert!(!view.dragging());
        for image in [0, 1] {
            assert_eq!(view.bounds(image), photos().bounds(image));
        }
        view.zoom(0.5, Some((0, point(35., 55.))));
        assert_eq!(view.bounds(0).origin, point(80., 60.));
        assert!(!view.begin(0, point(10., 20.), false));
        view.zoom(2., None);
        assert_eq!(view.bounds(0).origin, point(-160., -60.));
    }

    #[test]
    fn dragging_is_relative_to_the_source_and_crossing_the_gutter_keeps_the_same_side() {
        let mut view = photos();
        view.zoom(5., None);
        let [a, b] = [0, 1].map(|i| view.bounds(i));
        assert!(view.begin(0, point(120., 80.), false));
        assert!(view.drag_to(point(200., 40.)));
        near(view.bounds(0).origin.x, a.origin.x + 80.);
        near(view.bounds(0).origin.y, a.origin.y - 40.);
        near(view.bounds(1).origin.x, b.origin.x + 25.);
        near(view.bounds(1).origin.y, b.origin.y - 50.);
        view.end();
        let fixed = view.bounds(1);
        assert!(view.begin(0, point(200., 40.), true));
        assert!(view.drag_to(point(560., 130.)));
        near(view.bounds(0).origin.x, a.origin.x + 440.);
        assert_eq!(view.bounds(1), fixed);
        assert!(view.end());
        let released = view.bounds(0);
        assert!(!view.drag_to(point(134., 200.)));
        assert_eq!(view.bounds(0), released);
    }

    #[test]
    fn independent_alignment_survives_linked_zoom_and_tiny_trackpad_steps() {
        let mut view = photos();
        view.zoom(4., None);
        view.begin(1, point(30., 50.), true);
        view.drag_to(point(50., 70.));
        view.end();
        let before = [0, 1].map(|i| view.bounds(i));
        let cursor = Some((1, point(115., 59.)));
        for n in 1..=80 {
            view.zoom(4. + n as f32 / 80., cursor);
        }
        near(view.shift[1].x - view.shift[0].x, 20. / 400.);
        near(view.shift[1].y - view.shift[0].y, 20. / 800.);
        view.zoom(4., cursor);
        for (i, b) in before.into_iter().enumerate() {
            near(view.bounds(i).origin.x, b.origin.x);
            near(view.bounds(i).origin.y, b.origin.y);
        }
    }

    #[test]
    fn extreme_aspect_ratios_remain_bounded_without_amplifying_the_short_axis() {
        let mut view = Pan::new([size(1., 60_000.), size(60_000., 1.)]);
        view.resize(size(338., 330.));
        view.zoom(3., None);
        view.begin(0, point(169., 100.), false);
        view.drag_to(point(170., 101.));
        near(view.bounds(1).origin.x, -337.);
        near(view.bounds(0).origin.y, -329.);
        for p in [point(1e6, -1e6), point(-1e6, 1e6)] {
            view.drag_to(p);
            for i in 0..2 {
                let b = view.bounds(i);
                for (start, span, pane) in [
                    (b.origin.x, b.size.width, 338.),
                    (b.origin.y, b.size.height, 330.),
                ] {
                    if span > pane {
                        assert!(start <= 0. && start + span >= pane);
                    } else {
                        assert!(span >= 1.);
                        near(2. * start + span, pane);
                    }
                }
            }
        }
    }

    #[test]
    fn stationary_or_invalid_events_do_not_repaint_or_poison_the_next_drag() {
        let mut view = photos();
        let p = point(42., 67.);
        assert!(!view.begin(1, p, false));
        view.zoom(5., None);
        let original = view.bounds(1);
        assert!(!view.zoom(5., Some((1, p))));
        assert!(!view.zoom(f32::NAN, None));
        view.begin(1, p, false);
        assert!(!view.drag_to(p));
        assert!(!view.drag_to(point(f32::INFINITY, 20.)));
        assert_eq!(original, view.bounds(1));
        assert!(view.drag_to(point(43., 67.)));
        near(view.bounds(1).origin.x, original.origin.x + 1.);
        assert!(view.end());
        assert!(!view.end());
    }

    #[test]
    fn hitting_an_edge_creates_no_dead_travel_when_reversing() {
        let mut view = photos();
        view.zoom(2., None);
        view.begin(0, point(0., 0.), false);
        view.drag_to(point(1000., -1000.));
        assert_eq!(view.bounds(0).origin, point(0., -120.));
        assert!(!view.drag_to(point(1100., -1100.)));
        view.drag_to(point(1099., -1099.));
        near(view.bounds(0).origin.x, -1.);
        near(view.bounds(0).origin.y, -119.);
        assert_eq!(view.bounds(1).origin.x, 60.);
        view.resize(size(640., 100.));
        assert!(!view.dragging());
        assert_eq!(view.bounds(0).origin.x, 120.);
    }
}
