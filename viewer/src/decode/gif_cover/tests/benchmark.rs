// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

// Previous indexed sampler, only for timing. Share the clipping geometry to
// isolate the color change; correctness uses the independent full canvas.
fn previous(cover: &Cover, w: u32, h: u32, cancel: &AtomicBool) -> Result<RgbaImage, Failure> {
    let mut image = RgbaImage::new(w, h);
    let columns: Vec<_> = spans(cover.size.0, w, cover.left, cover.stride).collect();
    for row in spans(cover.size.1, h, cover.top, cover.rows.len()) {
        checked(cancel)?;
        let offsets = &cover.rows[row.patch];
        for col in &columns {
            let count = col.samples * row.samples;
            let pixel = &mut image[(col.output, row.output)];
            if count == 1 {
                *pixel = cover.colors[cover.indices[offsets[0] + col.patch.start] as usize];
                continue;
            }
            let mut sums = [count / 2; 4];
            for &offset in offsets {
                let line = &cover.indices[offset + col.patch.start..offset + col.patch.end];
                for &index in line {
                    for (sum, value) in sums.iter_mut().zip(cover.colors[index as usize].0) {
                        *sum += u32::from(value);
                    }
                }
            }
            pixel.0 = if count.is_power_of_two() {
                sums.map(|v| (v >> count.trailing_zeros()) as u8)
            } else {
                sums.map(|v| (v / count) as u8)
            };
        }
    }
    Ok(image)
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_gif_weight -- --ignored --nocapture"]
fn benchmark_gif_weight() {
    let cancel = AtomicBool::new(false);
    for (side, patch, edge, transparent) in [
        (512, 512, 256, Some(1)),
        (2048, 2048, 512, None),
        (2048, 2048, 512, Some(1)),
        (2048, 2048, 1280, Some(1)),
        (4096, 37, 512, None),
    ] {
        let offset = side - patch;
        let indices: Vec<_> = (0..usize::from(patch).pow(2))
            .map(|i| ((i + i / 11) % 4) as u8)
            .collect();
        let data = indexed(
            (side, side),
            (offset, offset, patch, patch),
            transparent,
            &indices,
        );
        let cover = read_cover(data.as_slice(), &cancel).unwrap();
        let expected = reference(&data, edge);
        let mut samples = [Vec::new(), Vec::new()];
        for turn in 0..7 {
            for k in [turn % 2, 1 - turn % 2] {
                let start = Instant::now();
                let result = if k == 0 {
                    previous(&cover, edge, edge, &cancel).unwrap()
                } else {
                    cover.thumbnail(edge, edge, &cancel).unwrap()
                };
                samples[k].push(start.elapsed());
                if k == 0 && (transparent.is_some() || patch != side) {
                    assert!(
                        result
                            .pixels()
                            .zip(expected.pixels())
                            .all(|(a, b)| a[3] == b[3])
                    );
                    assert!(result != expected);
                } else {
                    assert!(result == expected);
                }
            }
        }
        let [old, new] = samples.map(|mut v| {
            v.sort_unstable();
            v[3]
        });
        println!(
            "GIF {side}², patch {patch}², transparent={transparent:?}, edge {edge}, 7 alternating rounds, median indexed sampling {old:?} → {new:?}"
        );
    }
}
