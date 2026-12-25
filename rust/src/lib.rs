// SPDX-License-Identifier: AGPL-3.0-only
//! Offline image comparison. The gallery supplies rows in the user's sort order.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod scan;

#[cfg(target_arch = "wasm32")]
mod wasm;

pub const LIMIT: usize = 100;

/// Matches the little-endian binary layout used by src/core/visual.ts.
/// The lightness sentinel -1.0 denotes an image without a usable swatch.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Visual {
    pub fingerprint: u64,
    pub lightness: f64,
    pub a: f64,
    pub b: f64,
}

impl Visual {
    fn chroma_distance(self, other: Self) -> f64 {
        if self.lightness < 0.0 || other.lightness < 0.0 {
            return 20.0;
        }
        let dl = self.lightness - other.lightness;
        let da = self.a - other.a;
        let db = self.b - other.b;
        (dl * dl + da * da + db * db).sqrt()
    }
}

/// Keep the best 100 matches without allocating or sorting the whole library.
/// A mask bit selects the active library or the current filtered subset.
/// Ties preserve the input ordering, including at the cutoff.
pub fn nearest(
    rows: &[Visual],
    flags: &[u8],
    mask: u8,
    seed: usize,
    result: &mut [u32; LIMIT],
) -> usize {
    let Some(&target) = rows.get(seed) else {
        return 0;
    };
    let mut scores = [f64::INFINITY; LIMIT];
    let mut count = 0;
    for (i, (&row, &flag)) in rows.iter().zip(flags).enumerate() {
        if flag & mask == 0 || i == seed {
            continue;
        }
        let weight = (target.fingerprint ^ row.fingerprint).count_ones() as f64;
        if weight >= scores[LIMIT - 1] {
            continue;
        }
        let score = weight + 0.4 * target.chroma_distance(row);
        if score >= scores[LIMIT - 1] {
            continue;
        }
        let pos = scores[..count].partition_point(|&v| v <= score);
        let end = count.min(LIMIT - 1);
        scores.copy_within(pos..end, pos + 1);
        result.copy_within(pos..end, pos + 1);
        scores[pos] = score;
        result[pos] = i as u32;
        count = end + 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_layout_is_stable() {
        assert_eq!(std::mem::size_of::<Visual>(), 32);
        assert_eq!(std::mem::offset_of!(Visual, lightness), 8);
        assert_eq!(std::mem::offset_of!(Visual, b), 24);
    }

    #[test]
    fn ties_remain_in_view_order_and_exclude_the_query() {
        let rows = [Visual::default(); 150];
        let mut result = [0; LIMIT];
        let n = nearest(&rows, &[1; 150], 1, 5, &mut result);
        assert_eq!(n, LIMIT);
        assert_eq!(&result[..6], &[0, 1, 2, 3, 4, 6]);
        assert_eq!(result[LIMIT - 1], 100);
    }

    #[test]
    fn masks_and_color_penalty_change_order() {
        let mut rows = [Visual::default(); 5];
        rows[1].fingerprint = u64::MAX;
        rows[2].lightness = -1.0;
        rows[3].lightness = 25.0;
        rows[4].fingerprint = 1 << 63;
        let mut result = [0; LIMIT];
        let flags = [0, 1, 3, 2, 3];
        let n = nearest(&rows, &flags, 1, 0, &mut result);
        assert_eq!(&result[..n], &[4, 2, 1]);
        let n = nearest(&rows, &flags, 2, 0, &mut result);
        assert_eq!(&result[..n], &[4, 2, 3]);
        assert_eq!(nearest(&rows, &flags, 2, 5, &mut result), 0);
    }
}
