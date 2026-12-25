// SPDX-License-Identifier: AGPL-3.0-only
import { cpus } from 'node:os';
import { emptyFilters, newCatalog } from '../src/core/model.ts';
import { SearchIndex } from '../src/core/search.ts';
import { sample } from '../tests/fixtures.mjs';

const module = process.argv.includes('--rust')
  ? new WebAssembly.Module(await (await import('./rust.mjs')).buildRust(true))
  : null;
console.log(
  'Node ' +
    process.versions.node +
    ' | ' +
    cpus()[0].model +
    ' | 视觉索引 ' +
    (module ? 'Rust/Wasm' : 'TypeScript') +
    ' | 色彩匹配 TypeScript',
);
const catalog = newCatalog();
for (let i = 0; i < 100000; i++) {
  const asset = sample(i);
  asset.fingerprint = asset.id.slice(48);
  asset.colors = Array.from({ length: 6 }, (_, j) => '#' + asset.id.slice(j * 6, j * 6 + 6));
  catalog.assets.set(asset.id, asset);
}
const index = new SearchIndex(catalog.assets.values(), module);
index.query(emptyFilters, catalog);
function memory() {
  globalThis.gc?.();
  const { heapUsed, external } = process.memoryUsage();
  return ((heapUsed + external) / 2 ** 20).toFixed(1);
}
const before = memory();
if (!process.argv.includes('--cold')) {
  const start = performance.now();
  let max = 0,
    slices = 0;
  for (;;) {
    const at = performance.now();
    const done = index.warm();
    max = Math.max(max, performance.now() - at);
    slices++;
    if (done) break;
  }
  console.log(
    '模拟空闲预热 ' +
      slices +
      ' 片 · 总计 ' +
      (performance.now() - start).toFixed(2) +
      ' ms · 最长 ' +
      max.toFixed(2) +
      ' ms',
  );
}
const warmed = memory();
const colors = [
  '#5476cd',
  '#16379e',
  '#116701',
  '#294545',
  '#7dee90',
  '#faefed',
  '#2e8733',
  '#f5a0ad',
  '#329871',
  '#faddb7',
];
const times = [];
let count = 0;
for (let i = 0; i < 49; i++) {
  const at = performance.now();
  count += index.query(
    { ...emptyFilters, color: colors[i % colors.length], tolerance: 9 },
    catalog,
  ).length;
  times.push(performance.now() - at);
}
const after = memory();
const sorted = times.slice(4).sort((a, b) => a - b);
console.log(
  '10 万条 × 6 色 · 首次 ' +
    times[0].toFixed(2) +
    ' ms · 后 45 次 p50 ' +
    sorted[22].toFixed(2) +
    ' ms / p95 ' +
    sorted[42].toFixed(2) +
    ' ms · 49 次累计命中 ' +
    count,
);
if (globalThis.gc)
  console.log(
    'GC 后 heapUsed + external · 预热前 / 预热后 / 查询后 ' +
      [before, warmed, after].join(' / ') +
      ' MiB',
  );
else console.log('使用 node --expose-gc scripts/bench-color.mjs 可查看内存占用');
