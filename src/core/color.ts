// SPDX-License-Identifier: AGPL-3.0-only

type Point = [number, number, number];
const linear = (x: number) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);

const channels = Float64Array.from({ length: 256 }, (_, v) => linear(v / 255));

// Oklab coordinates scaled to keep the tolerance slider readable.
export function toLab(hex: string): Point {
  const value = parseInt(hex.slice(1), 16);
  const r = channels[value >>> 16],
    g = channels[(value >>> 8) & 255],
    b = channels[value & 255];
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    100 * (0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s),
    100 * (1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s),
    100 * (0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s),
  ];
}
export function distance(a: Point, b: Point) {
  return (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2;
}

export function palette(pixels: Uint8ClampedArray): string[] {
  const bins = new Map<number, number[]>();
  for (let i = 0; i < pixels.length; i += 4) {
    if (pixels[i + 3] < 100) continue;
    const [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
    const key = (r >> 4) * 256 + (g >> 4) * 16 + (b >> 4);
    const bin = bins.get(key) ?? [0, 0, 0, 0];
    bin[0]++;
    bin[1] += r;
    bin[2] += g;
    bin[3] += b;
    bins.set(key, bin);
  }
  const chosen: Point[] = [];
  const result: string[] = [];
  for (const [count, r, g, b] of [...bins.values()].sort((a, b) => b[0] - a[0])) {
    const hex =
      '#' +
      [r, g, b]
        .map((c) =>
          Math.round(c / count)
            .toString(16)
            .padStart(2, '0'),
        )
        .join('');
    const point = toLab(hex);
    if (chosen.some((other) => distance(point, other) < 65)) continue;
    chosen.push(point);
    result.push(hex);
    if (result.length === 6) break;
  }
  return result;
}

// Horizontal differences in a 9 × 8 luminance sample, encoded as 64 bits.
export function differenceHash(data: Uint8ClampedArray) {
  const light = (i: number) => data[i] * 0.299 + data[i + 1] * 0.587 + data[i + 2] * 0.114;
  let result = '';
  for (let y = 0; y < 8; y++) {
    let row = 0;
    for (let x = 0; x < 8; x++) {
      const i = (y * 9 + x) * 4;
      row = (row << 1) | Number(light(i) > light(i + 4));
    }
    result += row.toString(16).padStart(2, '0');
  }
  return result;
}
const weights = [0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4];
const hexDigit = new Uint8Array(128);
for (let i = 0; i < 16; i++) hexDigit[i.toString(16).charCodeAt(0)] = i;
export function hamming(a: string, b: string) {
  let d = 0;
  for (let i = 0; i < 16; i++) d += weights[hexDigit[a.charCodeAt(i)] ^ hexDigit[b.charCodeAt(i)]];
  return d;
}
