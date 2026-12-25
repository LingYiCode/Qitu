// SPDX-License-Identifier: AGPL-3.0-only
//! Build-time only. Rasterize the original illustrations one by one, then
//! package a ready-to-open library. User files never enter the SVG renderer.
use crate::visual;
use image::{
    ExtendedColorType, ImageEncoder, RgbaImage,
    codecs::{
        png::{CompressionType, FilterType, PngEncoder},
        webp::WebPEncoder,
    },
    imageops,
};
use resvg::{tiny_skia, usvg};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{env, fmt::Write, fs, path::PathBuf};

fn options() -> usvg::Options<'static> {
    let mut options = usvg::Options::default();
    let db = options.fontdb_mut();
    let fonts = env::var_os("QITU_FONT_DIR")
        .map(PathBuf::from)
        .or_else(|| env::var_os("SystemRoot").map(|p| PathBuf::from(p).join("Fonts")));
    if let Some(fonts) = fonts {
        for file in ["arial.ttf", "arialbd.ttf", "segoeui.ttf", "segoeuib.ttf"] {
            if let Ok(data) = fs::read(fonts.join(file)) {
                db.load_font_data(data);
            }
        }
    }
    if db.is_empty() {
        db.load_system_fonts();
    }
    // These five headings use Latin text. Never embed a font or consult the
    // runtime user's installed fonts when opening the example.
    for family in [
        "Arial",
        "Liberation Sans",
        "DejaVu Sans",
        "Segoe UI",
        "Helvetica",
    ] {
        if db
            .faces()
            .any(|f| f.families.iter().any(|(name, _)| name == family))
        {
            db.set_sans_serif_family(family);
            break;
        }
    }
    options
}

pub fn build() {
    println!("cargo:rerun-if-env-changed=QITU_FONT_DIR");
    for file in [
        "src/manager/art.json",
        "src/manager/art.rs",
        "src/organizer/visual.rs",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    let options = options();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let art: Vec<Value> = serde_json::from_str(include_str!("art.json")).expect("invalid demo art");
    let mut generated = String::from("const FILES: &[(&str, &[u8])] = &[\n");
    let mut folders = Vec::<Value>::new();
    let mut rows = Vec::new();
    for (i, drawing) in art.iter().enumerate() {
        let tree = usvg::Tree::from_str(drawing["svg"].as_str().unwrap(), &options).unwrap();
        let (w, h) = (tree.size().width() as u32, tree.size().height() as u32);
        let mut pixels = tiny_skia::Pixmap::new(w, h).unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixels.as_mut(),
        );
        // The SVGs have opaque backgrounds, so premultiplied channels are RGB.
        let image = RgbaImage::from_raw(w, h, pixels.take()).unwrap();
        let mut png = Vec::new();
        PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Sub)
            .write_image(&image, w, h, ExtendedColorType::Rgba8)
            .unwrap();
        let id = format!("{:x}", Sha256::digest(&png));
        let thumb = imageops::thumbnail(&image, w * 360 / w.max(h), h * 360 / w.max(h));
        let (colors, fingerprint) = visual::analyze(&thumb);
        let mut webp = Vec::new();
        WebPEncoder::new_lossless(&mut webp)
            .write_image(
                &thumb,
                thumb.width(),
                thumb.height(),
                ExtendedColorType::Rgba8,
            )
            .unwrap();
        for (kind, ext, bytes) in [("originals", "png", &png), ("thumbnails", "webp", &webp)] {
            let file = format!("{i}.{ext}");
            fs::write(out.join(&file), bytes).unwrap();
            let path = format!("{kind}/{}/{id}.{ext}", &id[..2]);
            writeln!(generated, "({path:?}, include_bytes!({file:?})),").unwrap();
        }
        let folder = &drawing["folder"];
        if !folders.iter().any(|f| f["name"] == *folder) {
            folders.push(json!({"id":folder,"name":folder,"parent":""}));
        }
        let rating = [5, 4, 0, 3][i % 4];
        rows.push(json!({
            "id":id,"name":drawing["title"],"ext":"png","width":w,"height":h,
            "size":png.len(),"created":i,"modified":i,"duration":0,"colors":colors,
            "fingerprint":fingerprint, "rating":rating,"favorite":i==0 || i%4==1,
            "tags":[drawing["tag"],folder],"folders":[folder],"source":"","removed":0,
            "note":if i==0 {"暮色中的远山与河流，适合作为配色参考。"} else {""}
        }));
    }
    let smart = json!([{"id":"top-rated","name":"高分灵感","filters":{
        "scope":"all","folder":"","text":"","tags":[],"ext":"","shape":"","rating":4,
        "minWidth":0,"minHeight":0,"color":"","tolerance":18,"similar":""
    }}]);
    let index = json!({"rev":1,"change":{"put":rows,"folders":folders,"smart":smart}});
    fs::write(out.join("sample-index.json"), index.to_string()).unwrap();
    generated.push_str("];\n");
    fs::write(out.join("sample-files.rs"), generated).unwrap();
}
