// SPDX-License-Identifier: AGPL-3.0-only
import { layout } from '../src/core/layout.ts';
import { performance } from 'node:perf_hooks';

const count = Number(process.argv[2] || 100000);
if (!Number.isInteger(count) || count < 1 || count > 1000000)
  throw new Error('记录数应为 1 至 1000000');
if (!global.gc) throw new Error('请使用 npm run bench:layout 启动');
const items = Array.from({ length: count }, (_, i) => ({
  width: 800 + ((i * 43) % 2500),
  height: 600 + ((i * 7) % 1900),
}));
function build() {
  return layout(items, 1336, 210, 'masonry', true);
}
function size() {
  const { heapUsed, arrayBuffers } = process.memoryUsage();
  return heapUsed + arrayBuffers;
}
for (let i = 0; i < 8; i++) build();
global.gc();
const before = size();
const retained = build();
global.gc();
const difference = size() - before;
console.log(
  count.toLocaleString() +
    ' 项瀑布流 · ' +
    retained.columns +
    ' 列 · 布局约占 ' +
    (difference / 1048576).toFixed(2) +
    ' MiB',
);
const timings = [];
let tiles = 0;
for (let i = 0; i < 40; i++) {
  const start = performance.now();
  const grid = build();
  timings.push(performance.now() - start);
  tiles += grid.visible(((i + 1) * grid.height) / 42, 864).length;
}
timings.sort((a, b) => a - b);
console.log(
  '40 次重排 p50 ' +
    timings[19].toFixed(2) +
    ' ms · p95 ' +
    timings[37].toFixed(2) +
    ' ms · 平均窗口 ' +
    (tiles / 40).toFixed(1) +
    ' 项',
);
console.log('占用估算采用回收后的堆和数组缓冲区增量，存在采样误差。仅测布局，未加载图片。');
