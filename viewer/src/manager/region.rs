// SPDX-License-Identifier: AGPL-3.0-only
//! Conversion between preview coordinates (logical pixels) and v1 image ratios.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Region {
    pub fn read(mark: &Value) -> Option<Self> {
        if mark["kind"] != "area"
            || mark["id"].as_str()?.is_empty()
            || mark["text"].as_str()?.trim().is_empty()
        {
            return None;
        }
        let r = Self::deserialize(&mark["region"]).ok()?;
        (r.x >= 0.
            && r.y >= 0.
            && r.width > 0.
            && r.height > 0.
            && r.x + r.width <= 1.000001
            && r.y + r.height <= 1.000001)
            .then_some(r)
    }

    pub fn between([x, y]: [f64; 2], [u, v]: [f64; 2]) -> Self {
        Self {
            x: x.min(u),
            y: y.min(v),
            width: (x - u).abs(),
            height: (y - v).abs(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Picture {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Picture {
    // Start only inside the image, then clamp the drag at the nearest edge.
    pub fn local(self, x: f32, y: f32, start: bool) -> Option<[f64; 2]> {
        if self.width <= 0.
            || self.height <= 0.
            || !self.width.is_finite()
            || !self.height.is_finite()
        {
            return None;
        }
        let x = (x - self.left) as f64 / self.width as f64;
        let y = (y - self.top) as f64 / self.height as f64;
        if !x.is_finite()
            || !y.is_finite()
            || start && (!(0.0..=1.).contains(&x) || !(0.0..=1.).contains(&y))
        {
            return None;
        }
        Some([x.clamp(0., 1.), y.clamp(0., 1.)])
    }

    pub fn project(self, r: Region) -> Self {
        Self {
            left: self.left + self.width * r.x as f32,
            top: self.top + self.height * r.y as f32,
            width: self.width * r.width as f32,
            height: self.height * r.height as f32,
        }
    }

    pub fn large_enough(self) -> bool {
        self.width >= 4. && self.height >= 4.
    }
}
