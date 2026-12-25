// SPDX-License-Identifier: AGPL-3.0-only
import { toLab } from './color.ts';
import type { Asset } from './model.ts';

type Row = { item: Asset; colors?: ReturnType<typeof toLab>[] };
type Kernel = {
  memory: WebAssembly.Memory;
  allocate: (n: number) => number;
  flags: () => number;
  matches: () => number;
  rank: (seed: number, mask: number) => number;
};

let loaded: WebAssembly.Module | null | undefined;
export function visualModule() {
  if (loaded !== undefined) return loaded;
  loaded = null;
  if (typeof __RUST_WASM__ !== 'undefined' && __RUST_WASM__) {
    try {
      const bytes = Uint8Array.from(atob(__RUST_WASM__), (c) => c.charCodeAt(0));
      loaded = new WebAssembly.Module(bytes);
    } catch {
      // Managed browsers may block Wasm even with an explicit CSP.
    }
  }
  return loaded;
}

const limit = 100;
const stride = 32;
const hex = new Uint8Array(128);
for (let n = 0; n < 16; n++) hex[n.toString(16).charCodeAt(0)] = n;
export function word(hash: string, offset: number) {
  let value = 0;
  for (let j = offset; j < offset + 8; j++) value = (value << 4) | hex[hash.charCodeAt(j)];
  return value;
}
export function popcount(x: number) {
  x -= (x >>> 1) & 0x55555555;
  x = (x & 0x33333333) + ((x >>> 2) & 0x33333333);
  return (((x + (x >>> 4)) & 0x0f0f0f0f) * 0x01010101) >>> 24;
}

// One contiguous table per active sort. Changing the query only touches the
// visibility bits. Updating a name, note or rating normally reuses the table.
export class VisualIndex {
  readonly rows: Row[];
  readonly flags: Uint8Array;
  private bits: Uint32Array;
  private lab: Float64Array;
  private result: Uint32Array;
  private wasm?: Kernel;
  private packed = 0;

  constructor(rows: Row[], module: WebAssembly.Module | null = visualModule()) {
    this.rows = rows;
    let buffer: ArrayBuffer;
    let offset = 0;
    if (module) {
      const wasm = new WebAssembly.Instance(module).exports as unknown as Kernel;
      offset = wasm.allocate(rows.length);
      buffer = wasm.memory.buffer;
      this.flags = new Uint8Array(buffer, wasm.flags(), rows.length);
      this.result = new Uint32Array(buffer, wasm.matches(), limit);
      this.wasm = wasm;
    } else {
      buffer = new ArrayBuffer(rows.length * stride);
      this.flags = new Uint8Array(rows.length);
      this.result = new Uint32Array(limit);
    }
    this.bits = new Uint32Array(buffer, offset, rows.length * 8);
    this.lab = new Float64Array(buffer, offset, rows.length * 4);
  }

  // Warm part of the table while idle. A foreground request only has to
  // finish the unfilled tail before reading flags or submitting a query.
  fill(amount = Infinity) {
    const { rows } = this;
    const end = Math.min(this.packed + amount, rows.length);
    for (let i = this.packed; i < end; i++) {
      const { item, colors } = rows[i];
      this.flags[i] = item.removed ? 0 : 1;
      this.bits[i * 8] = word(item.fingerprint, 8);
      this.bits[i * 8 + 1] = word(item.fingerprint, 0);
      const color = colors?.[0] ?? (item.colors.length ? toLab(item.colors[0]) : null);
      this.lab[i * 4 + 1] = color ? color[0] : -1;
      if (color) {
        this.lab[i * 4 + 2] = color[1];
        this.lab[i * 4 + 3] = color[2];
      }
    }
    this.packed = end;
    return end === rows.length;
  }

  beginFilter() {
    this.fill();
    const { flags } = this;
    for (let i = 0; i < flags.length; i++) flags[i] &= 1;
  }

  nearest(seed: Row, filtered = false) {
    this.fill();
    const index = this.rows.indexOf(seed);
    if (index < 0) return [];
    const mask = filtered ? 2 : 1;
    const count = this.wasm ? this.wasm.rank(index, mask) : this.rank(index, mask);
    const items: Asset[] = [];
    for (let i = 0; i < count; i++) items.push(this.rows[this.result[i]].item);
    return items;
  }

  private rank(index: number, mask: number) {
    const { bits, lab, flags, result } = this;
    const scores = new Float64Array(limit).fill(Infinity);
    const x = bits[index * 8],
      y = bits[index * 8 + 1];
    const l = lab[index * 4 + 1],
      a = lab[index * 4 + 2],
      b = lab[index * 4 + 3];
    let count = 0;
    for (let i = 0; i < flags.length; i++) {
      if (!(flags[i] & mask) || i === index) continue;
      const weight = popcount(x ^ bits[i * 8]) + popcount(y ^ bits[i * 8 + 1]);
      if (weight >= scores[limit - 1]) continue;
      let delta = 20;
      const light = lab[i * 4 + 1];
      if (l >= 0 && light >= 0) {
        const dl = l - light,
          da = a - lab[i * 4 + 2],
          db = b - lab[i * 4 + 3];
        delta = Math.sqrt(dl * dl + da * da + db * db);
      }
      const score = weight + delta * 0.4;
      if (score >= scores[limit - 1]) continue;
      let lo = 0,
        hi = count;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        if (scores[mid] <= score) lo = mid + 1;
        else hi = mid;
      }
      const end = Math.min(count, limit - 1);
      scores.copyWithin(lo + 1, lo, end);
      result.copyWithin(lo + 1, lo, end);
      scores[lo] = score;
      result[lo] = i;
      count = end + 1;
    }
    return count;
  }
}
