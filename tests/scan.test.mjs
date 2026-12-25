// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { hamming, distance, toLab } from '../src/core/color.ts';
import { packImages, scanImages, scanPacked, thresholds } from '../src/core/scan.ts';
import { buildRust, toolchain } from '../scripts/rust.mjs';
import { sample } from './fixtures.mjs';

const signal = () => new AbortController().signal;

// Deliberately avoid the production band index and packed representation.
function exhaustive(items, mode) {
  const [maxBits, maxDistance, maxAspect] = thresholds[mode];
  const colors = items.map((a) => toLab(a.colors[0]));
  const anchors = [];
  return Uint32Array.from(items, (item, i) => {
    let best = Infinity,
      root = i;
    for (const j of anchors) {
      const other = items[j];
      const x = item.width / item.height,
        y = other.width / other.height;
      if (Math.abs(x - y) > maxAspect * Math.max(x, y)) continue;
      const bits = hamming(item.fingerprint, other.fingerprint);
      if (bits > maxBits) continue;
      const d = Math.sqrt(distance(colors[i], colors[j]));
      const score = bits + 0.4 * d;
      if (d <= maxDistance && score < best) {
        best = score;
        root = j;
      }
    }
    if (root === i) anchors.push(i);
    return root;
  });
}

async function compare(module) {
  const items = [];
  for (let i = 0; i < 1490; i++) {
    const a = sample(i);
    // Exercise dense bands, sparse bands, empty spaces between candidates,
    // negative log-aspect bins and almost-identical cross-boundary colors.
    a.fingerprint = i % 4 ? 'ff00ff00ff00ff00' : a.id.slice(3, 19);
    a.width = i % 3 ? 1000 + (i % 47) : 600 + (i % 391);
    a.height = 1024;
    a.colors = ['#' + a.id.slice(21, 27)];
    if (i % 8 === 6) {
      const prev = items[i - 1];
      a.colors = prev.colors;
      a.width = prev.width + 3;
      a.fingerprint = (BigInt('0x' + prev.fingerprint) ^ 0x8000000080000080n)
        .toString(16)
        .padStart(16, '0');
    }
    items.push(a);
  }
  const { data } = await packImages(items, signal());
  assert.equal(data.byteLength, 40 * items.length);
  for (const sensitivity of ['strict', 'balanced', 'loose']) {
    const got = await scanPacked({ data, sensitivity, module });
    assert.deepEqual(got, exhaustive(items, sensitivity), sensitivity);
  }
}

test('grouping matches exhaustive search for dense and sparse bands in TypeScript', () =>
  compare(null));
test('Rust/Wasm grouping matches exhaustive search at all thresholds', async (t) => {
  if (!process.env.QITU_REQUIRE_RUST && !(await toolchain()))
    return t.skip('未安装 Rust/Wasm 工具链');
  await compare(new WebAssembly.Module(await buildRust(true)));
});

test('scan skips removed and unsupported items, preserves input order and rejects indirect matches', async () => {
  const items = [
    sample(1, { fingerprint: '0000000000000000' }),
    sample(2, { removed: 1 }),
    sample(3, { ext: 'webm' }),
    sample(4, { colors: [] }),
    sample(5, { fingerprint: '0000000000000003' }),
    sample(6, { fingerprint: '000000000000000f' }),
    sample(7, { fingerprint: '0000000000000001' }),
    sample(8, { fingerprint: '0000000000000000', colors: ['#112244'] }),
    sample(9, { fingerprint: '0000000000000000', height: 1200 }),
  ];
  const progress = [];
  assert.deepEqual(await scanImages(items, 'balanced', signal(), (ratio) => progress.push(ratio)), [
    [items[0], items[4], items[6]],
  ]);
  assert.equal(progress[0], 0);
  assert.equal(progress.at(-1), 1);
  assert.deepEqual(
    progress,
    progress.slice().sort((a, b) => a - b),
  );
  assert.deepEqual(await scanImages(items, 'strict', signal()), []);
  assert.deepEqual(await scanImages([], 'loose', signal()), []);
});

test('scan cancels before work, after packing or during a background slice, and validates buffers', async () => {
  const abort = new AbortController();
  const items = [sample(1), sample(2)];
  await assert.rejects(
    scanImages(items, 'balanced', abort.signal, (n) => {
      if (n >= 0.35) abort.abort();
    }),
    { name: 'AbortError' },
  );
  await assert.rejects(scanImages(items, 'balanced', abort.signal), { name: 'AbortError' });
  const req = { module: null, data: new ArrayBuffer(41), sensitivity: 'balanced' };
  await assert.rejects(scanPacked(req), /参数无效/);
  await assert.rejects(
    scanPacked({ ...req, data: new ArrayBuffer(40), sensitivity: 'unknown' }),
    /参数无效/,
  );
  const controller = new AbortController();
  const packed = await packImages(Array(100000).fill(items[0]), signal());
  const task = scanPacked({ ...req, data: packed.data }, controller.signal, () =>
    controller.abort(),
  );
  await assert.rejects(task, { name: 'AbortError' });
});
