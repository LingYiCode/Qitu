// SPDX-License-Identifier: AGPL-3.0-only
use super::Visual;

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct ScanRow {
    pub visual: Visual,
    pub aspect: f64,
}

const BANDS: usize = 4;
const BUCKETS: usize = 1 << 16;
const NONE: u32 = u32::MAX;

fn key(hash: u64, band: usize) -> usize {
    let digits = hash >> (band * 8);
    band * BUCKETS + ((digits & 255) | ((digits >> 24) & 0xff00)) as usize
}

// A very common band (e.g. flat backgrounds) can otherwise dominate the
// scan. Split only dense bands by lightness and log aspect, always probing
// the surrounding 3 x 3 cells. Hash collisions only add exact comparisons.
const DENSE: u8 = 64;
const NEIGHBORS: [i32; 9] = [0, 1, -1, 53, -53, 52, -52, 54, -54];

pub struct Scan {
    counts: Vec<u8>,
    heads: Vec<u32>,
    links: Vec<[u32; BANDS]>,
    seen: Vec<u32>,
    roots: Vec<u32>,
    bits: u32,
    color: f64,
    aspect: f64,
}

impl Scan {
    pub fn new(rows: &[ScanRow], bits: u32, color: f64, aspect: f64) -> Self {
        let mut counts = vec![0u8; BANDS * BUCKETS];
        for row in rows {
            for band in 0..BANDS {
                let count = &mut counts[key(row.visual.fingerprint, band)];
                *count = count.saturating_add(1);
            }
        }
        Self {
            counts,
            heads: vec![NONE; BANDS * BUCKETS],
            links: vec![[NONE; BANDS]; rows.len()],
            seen: vec![NONE; rows.len()],
            roots: Vec::with_capacity(rows.len()),
            bits,
            color,
            aspect,
        }
    }

    /// At most three flipped bits leave at least one of four 16-bit bands
    /// unchanged. Only group representatives are indexed, avoiding chains.
    pub fn advance(&mut self, rows: &[ScanRow], end: usize) -> &[u32] {
        for i in self.roots.len()..end.min(rows.len()) {
            let row = rows[i];
            let mut root = i;
            let mut best = f64::INFINITY;
            let hash = row.visual.fingerprint;
            let mut cell = None;
            let mut bins = [0; BANDS];
            for (band, bin) in bins.iter_mut().enumerate() {
                let raw = key(hash, band);
                let dense = self.counts[raw] >= DENSE;
                let shift = if dense {
                    *cell.get_or_insert_with(|| {
                        // For the supported tolerances <= 0.04,
                        // -ln(1 - epsilon) < 1.1 * epsilon.
                        let l = (row.visual.lightness / (1.1 * self.color)).floor() as i32;
                        let r = (row.aspect.ln() / (1.1 * self.aspect)).floor() as i32;
                        l + r * 53
                    })
                } else {
                    0
                };
                *bin = band * BUCKETS + ((raw as i32 + shift) & 65535) as usize;
                let offsets = if dense {
                    &NEIGHBORS[..]
                } else {
                    &NEIGHBORS[..1]
                };
                for offset in offsets {
                    let head = band * BUCKETS + ((*bin as i32 + offset) & 65535) as usize;
                    let mut cursor = self.heads[head];
                    while cursor != NONE {
                        let k = cursor as usize;
                        cursor = self.links[k][band];
                        if self.seen[k] == i as u32 {
                            continue;
                        }
                        self.seen[k] = i as u32;
                        let candidate = rows[k];
                        let weight = (hash ^ candidate.visual.fingerprint).count_ones();
                        if weight > self.bits
                            || (row.aspect - candidate.aspect).abs()
                                > self.aspect * row.aspect.max(candidate.aspect)
                        {
                            continue;
                        }
                        let distance = row.visual.chroma_distance(candidate.visual);
                        let score = f64::from(weight) + 0.4 * distance;
                        if distance <= self.color && (score < best || (score == best && k < root)) {
                            root = k;
                            best = score;
                        }
                    }
                }
            }
            if root == i {
                for (band, bin) in bins.iter().copied().enumerate() {
                    self.links[i][band] = self.heads[bin];
                    self.heads[bin] = i as u32;
                }
            }
            self.roots.push(root as u32);
        }
        &self.roots
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(rows: &[ScanRow], bits: u32, color: f64, aspect: f64) -> Vec<u32> {
        let mut index = Scan::new(rows, bits, color, aspect);
        index.advance(rows, rows.len() / 2);
        index.advance(rows, rows.len()).to_vec()
    }

    fn row(fingerprint: u64) -> ScanRow {
        ScanRow {
            visual: Visual {
                fingerprint,
                ..Visual::default()
            },
            aspect: 1.0,
        }
    }

    #[test]
    fn find_three_changed_bands_but_avoid_chaining() {
        assert_eq!(std::mem::size_of::<ScanRow>(), 40);
        let rows = [row(0), row(0x010101), row(0x0f0101), row(0x01010101)];
        assert_eq!(scan(&rows, 3, 6.0, 0.02), [0, 0, 2, 3]);
        assert_eq!(scan(&rows, 0, 6.0, 0.02), [0, 1, 2, 3]);
    }

    #[test]
    fn geometry_and_palettes_can_reject_an_identical_hash() {
        let mut rows = [row(u64::MAX); 5];
        rows[1].aspect = 1.2;
        rows[2].visual.lightness = 30.0;
        rows[3].visual.lightness = -1.0;
        rows[4].aspect = 1.19;
        assert_eq!(scan(&rows, 2, 5.0, 0.02), [0, 1, 2, 3, 1]);
    }
}
