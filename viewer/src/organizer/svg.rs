// SPDX-License-Identifier: AGPL-3.0-only
//! Deliberately limited static SVG. Check the parsed XML tree before usvg sees
//! it. No CSS, image references, fonts, scripts, filters, reuse or animation.
use crate::decode::{Failure, Picture};
use image::RgbaImage;
use resvg::{
    tiny_skia,
    usvg::{self, roxmltree},
};
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) const MAX_BYTES: u64 = 128 * 1024;
const SVG_NS: &str = "http://www.w3.org/2000/svg";

fn permitted(doc: &roxmltree::Document<'_>) -> bool {
    let root = doc.root_element();
    let mut shapes = 0;
    let mut geometry = 0;
    if !root.has_tag_name((SVG_NS, "svg")) {
        return false;
    }
    for node in doc.descendants() {
        if node.is_pi() {
            return false;
        }
        if !node.is_element() {
            continue;
        }
        if node.tag_name().namespace() != Some(SVG_NS) || node.ancestors().count() > 16 {
            return false;
        }
        match node.tag_name().name() {
            "svg" if node == root => (),
            "g" | "desc" | "title" => (),
            "rect" | "circle" | "ellipse" | "path" | "polygon" | "polyline" | "line" => shapes += 1,
            _ => return false,
        }
        for attr in node.attributes() {
            if attr.namespace().is_some() {
                return false;
            }
            let v = attr.value().trim();
            let allowed = match attr.name() {
                "id" | "version" | "preserveAspectRatio" => v.len() <= 128,
                "d" | "points" | "viewBox" => {
                    geometry += v.len();
                    v.len() <= 8192 && !v.contains(['e', 'E']) && v.is_ascii()
                }
                "stroke" | "fill" | "color" | "fill-rule" | "stroke-linecap"
                | "stroke-linejoin" => {
                    v.len() <= 32 && v.bytes().all(|b| b == b'#' || b.is_ascii_alphanumeric())
                }
                "x" | "y" | "x1" | "x2" | "y1" | "y2" | "rx" | "ry" | "r" | "cx" | "cy"
                | "width" | "height" | "stroke-width" | "fill-opacity" | "stroke-opacity" => v
                    .strip_suffix("px")
                    .unwrap_or(v)
                    .parse::<f32>()
                    .is_ok_and(|n| n.abs() <= 32768.0),
                _ => false,
            };
            if !allowed {
                return false;
            }
        }
    }
    (1..=256).contains(&shapes) && geometry <= 32768
}

pub(crate) fn render(data: &[u8], edge: u32, cancel: &AtomicBool) -> Result<Picture, Failure> {
    if data.len() as u64 > MAX_BYTES {
        return Err(Failure::TooLarge);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    let xml = std::str::from_utf8(data).map_err(|_| Failure::Corrupt)?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 1024,
        entity_resolver: None,
    };
    let doc =
        roxmltree::Document::parse_with_options(xml, options).map_err(|_| Failure::Corrupt)?;
    if !permitted(&doc) {
        return Err(Failure::Corrupt);
    }
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_xmltree(&doc, &options).map_err(|_| Failure::Corrupt)?;
    if tree.root().children().is_empty() {
        return Err(Failure::Corrupt);
    }
    let size = tree.size();
    let width = size.width().ceil() as u32;
    let height = size.height().ceil() as u32;
    crate::decode::dimensions(width, height)?;
    let bounds = tree.root().abs_stroke_bounding_box();
    if [bounds.x(), bounds.y(), bounds.width(), bounds.height()]
        .iter()
        .any(|v| !v.is_finite() || v.abs() > 32768.0)
    {
        return Err(Failure::TooLarge);
    }
    let shapes = doc.descendants().filter(|n| n.is_element()).count() as u64;
    if shapes * u64::from(width) * u64::from(height) > 160_000_000 {
        return Err(Failure::TooLarge);
    }
    let scale = (edge as f32 / size.width().max(size.height())).min(1.0);
    let w = (size.width() * scale).round().max(1.) as u32;
    let h = (size.height() * scale).round().max(1.) as u32;
    if cancel.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    let mut frame = tiny_skia::Pixmap::new(w, h).ok_or(Failure::TooLarge)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut frame.as_mut(),
    );
    if cancel.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    let mut pixels = frame.take_demultiplied();
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let bgra = RgbaImage::from_raw(w, h, pixels).ok_or(Failure::Corrupt)?;
    Ok(Picture {
        bgra,
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn graphic(content: &str) -> Vec<u8> {
        format!(r#"<svg xmlns="{SVG_NS}" width="200" height="100">{content}</svg>"#).into_bytes()
    }

    #[test]
    fn basic_shapes_have_straight_alpha_and_scaled_geometry() {
        let input = graphic(
            r##"<g><rect width="120" height="70" fill="#ff4000" fill-opacity="0.5"/><path d="M 155 8 L 195 10 L 170 30 Z" fill="#00ff00"/></g>"##,
        );
        let p = render(&input, 100, &AtomicBool::new(false)).unwrap();
        assert_eq!((p.width, p.height), (200, 100));
        assert_eq!(p.bgra.dimensions(), (100, 50));
        let [b, g, r, a] = p.bgra[(5, 5)].0;
        assert!(b == 0 && g.abs_diff(64) <= 1 && r == 255 && a.abs_diff(128) <= 1);
        assert_eq!(p.bgra[(98, 48)].0, [0; 4]);
        assert_eq!(
            render(&input, 100, &AtomicBool::new(true)).unwrap_err(),
            Failure::Cancelled
        );
    }

    #[test]
    fn untrusted_features_external_entities_and_oversized_drawings_are_rejected() {
        let cancel = AtomicBool::new(false);
        for extra in [
            r#"<image href="file:///omitted.png"/>"#,
            r#"<image href="data:image/png,abc"/>"#,
            r#"<rect fill="url(external.svg)"/>"#,
            r#"<style>rect { fill: green; }</style>"#,
            r#"<path onclick="alert()"/>"#,
            r#"<script/>"#,
            r#"<use href="external.svg"/>"#,
            r#"<filter/>"#,
            r#"<animate/>"#,
            r#"<foreignObject/>"#,
            r#"<text>no fonts</text>"#,
        ] {
            let input = graphic(&format!(r#"<rect width="2" height="2"/>{extra}"#));
            assert!(render(&input, 32, &cancel).is_err());
        }
        let xml = format!(
            r#"<!DOCTYPE svg [<!ENTITY out SYSTEM "file:///omitted">]><svg xmlns="{SVG_NS}"><title>&out;</title><circle r="10"/></svg>"#
        );
        assert!(render(xml.as_bytes(), 32, &cancel).is_err());
        let xml =
            format!(r#"<svg xmlns="{SVG_NS}" width="5001" height="4000"><circle r="1"/></svg>"#);
        assert_eq!(
            render(xml.as_bytes(), 32, &cancel).unwrap_err(),
            Failure::TooLarge
        );
        assert!(render(&graphic(&"<circle r=\"1\"/>".repeat(257)), 32, &cancel).is_err());
        assert!(render(&vec![b' '; MAX_BYTES as usize + 1], 32, &cancel).is_err());
    }
}
