// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildRust, toolchain } from '../scripts/rust.mjs';
import { distance, hamming, toLab } from '../src/core/color.ts';
import { newCatalog, emptyFilters } from '../src/core/model.ts';
import { SearchIndex } from '../src/core/search.ts';
import { sample } from './fixtures.mjs';

function reference(seed, candidates) {
  const primary = seed.colors.length ? toLab(seed.colors[0]) : null;
  return candidates
    .filter((a) => a !== seed)
    .map((a) => {
      const d = primary && a.colors.length ? Math.sqrt(distance(primary, toLab(a.colors[0]))) : 20;
      return { item: a, score: hamming(seed.fingerprint, a.fingerprint) + 0.4 * d };
    })
    .sort((a, b) => a.score - b.score)
    .slice(0, 100)
    .map((x) => x.item.id);
}
function scenarios(module) {
  const catalog = newCatalog();
  const assets = Array.from({ length: 3707 }, (_, i) => {
    const a = sample(i, {
      tags: i % 7 ? ['a'] : ['b'],
      rating: i % 6,
      removed: i % 13 ? 0 : 1700000000000 - i,
    });
    a.fingerprint = i % 4 ? a.id.slice(0, 16) : 'f0'.repeat(8);
    a.colors = !(i % 9) ? [] : i % 4 ? ['#' + a.id.slice(19, 25)] : ['#ffffff'];
    catalog.assets.set(a.id, a);
    return a;
  });
  const index = new SearchIndex(assets, module);
  function run(i, filters = {}, order) {
    const seed = assets[i];
    const options = { ...emptyFilters, ...filters };
    const candidates = index.query(options, catalog, order);
    const actual = index.query({ ...options, similar: seed.id }, catalog, order);
    assert.deepEqual(
      actual.map((a) => a.id),
      reference(seed, candidates),
    );
  }
  for (const i of [8, 9, 2202]) {
    run(i);
    run(i, { tags: ['b'] });
    run(i, { rating: 4 });
    run(i, { tags: ['missing'] });
    run(i);
    run(i, { scope: 'trash' });
    run(i, { text: '坐标 -6' }, { key: 'name', desc: false });
    run(i, {}, { key: 'rating', desc: true });
  }
  function replace(i, patch) {
    const a = (assets[i] = { ...assets[i], ...patch });
    catalog.assets.set(a.id, a);
    index.update([a]);
  }
  run(8);
  replace(4, { removed: 1700000000000 });
  replace(12, { fingerprint: '0'.repeat(16), colors: [] });
  replace(8, { colors: ['#713377'], tags: ['b'] });
  replace(20, { favorite: true });
  run(8);
  run(12, { tags: ['b'] });
  index.update([], [assets[4].id, assets[16].id]);
  run(8);
  replace(16, { created: Date.now() });
  run(8);
  run(8, { tags: ['b'] });
}
test('portable similarity matches a full stable sort across edits, view switches and filters', () =>
  scenarios(null));
test('Rust/Wasm returns exactly the reference top 100 from the same packed data', async (t) => {
  if (!process.env.QITU_REQUIRE_RUST && !(await toolchain()))
    return t.skip('未安装 Rust/Wasm 工具链');
  const bytes = await buildRust(true);
  const module = new WebAssembly.Module(bytes);
  assert.deepEqual(WebAssembly.Module.imports(module), []);
  scenarios(module);
});
