// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { cpus } from 'node:os';
import { performance } from 'node:perf_hooks';
import { packImages, scanPacked } from '../src/core/scan.ts';
import { sample } from '../tests/fixtures.mjs';
import { buildRust } from './rust.mjs';

const count = Number(process.argv.slice(2).find((x) => !x.startsWith('--')) ?? 100000);
if (!Number.isInteger(count) || count < 2 || count > 1000000)
  throw new Error('图片数量应为 2 至 1000000');
const rust = await buildRust(process.argv.includes('--rust'));
const engines = [['TypeScript', null]];
if (rust) engines.unshift(['Rust / Wasm', new WebAssembly.Module(rust)]);
const items = [];
for (let i = 0; i < count; i++) {
  const a = sample(i);
  const previous = i % 20 === 19 ? items[i - 1] : null;
  a.fingerprint = previous?.fingerprint ?? a.id.slice(0, 16);
  a.width = previous?.width ?? 300 + ((i * 673) % 2701);
  a.height = previous?.height ?? 300 + ((i * 101) % 1709);
  a.colors = previous?.colors ?? ['#' + a.id.slice(16, 22)];
  items.push(a);
}
const start = performance.now();
const { data } = await packImages(items, new AbortController().signal);
console.log(
  'Node ' +
    process.versions.node +
    ' | ' +
    cpus()[0].model +
    ' | ' +
    count.toLocaleString() +
    ' 张合成图片',
);
console.log(
  '打包 ' +
    (performance.now() - start).toFixed(1) +
    ' ms（含主动让出时间）· ' +
    (data.byteLength / 1048576).toFixed(2) +
    ' MiB',
);
async function measure(label) {
  let baseline;
  console.log(label);
  for (const [name, module] of engines) {
    const req = { data, sensitivity: 'balanced', module };
    const roots = await scanPacked(req);
    if (baseline) assert.deepEqual(roots, baseline);
    baseline = roots;
    const samples = [];
    for (let j = 0; j < 5; j++) {
      const start = performance.now();
      await scanPacked(req);
      samples.push(performance.now() - start);
    }
    const matches = roots.reduce((sum, x, i) => sum + Number(i !== x), 0);
    samples.sort((a, b) => a - b);
    console.log(
      '  ' + name + ' · 中位数 ' + samples[2].toFixed(2) + ' ms · 匹配到已有组 ' + matches + ' 张',
    );
  }
}
await measure('混合指纹，每 20 张含一对重复特征');
const words = new Uint32Array(data);
for (let i = 0; i < count; i++) {
  words[i * 10] = 0;
  words[i * 10 + 1] = 0;
}
if (process.argv.includes('--stress')) await measure('所有指纹相同，主色与比例分散');
for (let i = 1; i < count; i++) words.copyWithin(i * 10, 0, 10);
await measure('所有指纹、主色与比例相同');
console.log('仅计分组内核，含初始化和 Wasm 数据复制，无图片解码、Worker 启动或界面绘制。');
