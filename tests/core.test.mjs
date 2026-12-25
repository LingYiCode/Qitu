// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { emptyFilters, newCatalog, sourceLink, safeName, formatBytes } from '../src/core/model.ts';
import { Counts, SearchIndex, parseQuery, summarize } from '../src/core/search.ts';
import { differenceHash, distance, hamming, palette, toLab } from '../src/core/color.ts';
import { layout } from '../src/core/layout.ts';
import { sample } from './fixtures.mjs';

const catalog = newCatalog();
catalog.folders = [
  { id: 'a', parent: '', name: '旅行' },
  { id: 'b', parent: 'a', name: '春天' },
];
const now = Date.now();
const one = sample(1, {
  name: '海报 11',
  tags: ['蓝色', '字体'],
  folders: ['a', 'b'],
  rating: 5,
  created: now - 800000000,
  note: 'New York',
  favorite: true,
});
const two = sample(2, {
  name: '海报 2',
  tags: ['蓝色'],
  folders: ['b'],
  width: 500,
  height: 900,
  colors: ['#11aa00'],
  created: now,
});
const three = sample(3, {
  name: '日落',
  ext: 'mp4',
  width: 1080,
  height: 1080,
  created: now,
  source: 'https://example.org',
});
const four = sample(4, { removed: now });
for (const a of [one, two, three, four]) catalog.assets.set(a.id, a);
const index = new SearchIndex(catalog.assets.values());
const query = (filters, order) => index.query({ ...emptyFilters, ...filters }, catalog, order, now);
test('case, Chinese, exclusions, phrases, tags, notes and URL search', () => {
  assert.deepEqual(parseQuery('蓝色 "new york" -红色'), {
    wanted: ['蓝色', 'new york'],
    excluded: ['红色'],
  });
  assert.deepEqual(query({ text: '海报 -字体' }), [two]);
  assert.deepEqual(query({ text: '"NEW YORK"' }), [one]);
  assert.deepEqual(query({ tags: ['蓝色', '字体'] }), [one]);
  assert.deepEqual(query({ text: 'ＥＸＡＭＰＬＥ' }), [three]);
  assert.deepEqual(query({ text: '海报' }, { key: 'name', desc: false }), [two, one]);
});
test('compound filters, color distance and shape', () => {
  assert.deepEqual(query({ scope: 'folder', folder: 'a', rating: 4, shape: 'landscape' }), [one]);
  assert.deepEqual(query({ color: '#13ab00', tolerance: 1 }), [two]);
  assert.deepEqual(query({ shape: 'portrait' }), [two]);
  assert.deepEqual(query({ ext: 'video', shape: 'square', minWidth: 1080 }), [three]);
  assert.deepEqual(query({ minHeight: 2000 }), []);
  assert.deepEqual(query({ similar: one.id }), [three, two]);
});
test('summary and scopes agree and ancestors are counted once', () => {
  const stats = summarize(catalog, now);
  for (const scope of ['loose', 'starred', 'recent', 'untagged', 'trash'])
    assert.equal(query({ scope }).length, stats[scope]);
  assert.equal(stats.folders.get('a'), 2);
  assert.equal(stats.total, 3);
  assert.equal(stats.tags.get('蓝色'), 2);
  assert.deepEqual(query({ scope: 'trash' }), [four]);
});
test('metadata edits preserve sibling and ancestor counts across trash and time boundaries', () => {
  const copy = { ...catalog, assets: new Map(catalog.assets) };
  let counts = new Counts(copy, now);
  function edit(fields, at = now) {
    const item = { ...copy.assets.get(one.id), ...fields };
    counts = counts.update(copy, { put: [item] }, at);
    copy.assets.set(one.id, item);
    assert.deepEqual(counts.value, summarize(copy, at));
  }
  edit({ favorite: false });
  edit({ note: '备注', rating: 3 });
  edit({ tags: ['天空'], favorite: true });
  edit({ folders: [] });
  edit({ removed: now });
  edit({ favorite: false });
  edit({ removed: 0 });
  edit({ ext: 'webp' });
  edit({ size: 12 });
  edit({ created: now - 7 * 86400000 + 1 });
  edit({ favorite: true }, now + 60000);
});
test('index updates invalidate cached sorting and text', () => {
  const idx = new SearchIndex([one]);
  const changed = { ...one, name: '暮色' };
  idx.query(emptyFilters, catalog);
  idx.update([changed]);
  assert.deepEqual(idx.query({ ...emptyFilters, text: '暮色' }, catalog), [changed]);
  idx.update([], [one.id]);
  assert.deepEqual(idx.query(emptyFilters, catalog), []);
});
test('color analysis skips transparent pixels and hashes luminance', () => {
  const pixels = Uint8ClampedArray.from([
    255, 0, 0, 255, 1, 2, 3, 0, 255, 0, 0, 255, 0, 255, 0, 255,
  ]);
  assert.deepEqual(palette(pixels), ['#ff0000', '#00ff00']);
  assert(distance(toLab('#101010'), toLab('#ffffff')) > 3000);
  const gradient = Uint8ClampedArray.from({ length: 9 * 8 * 4 }, (_, i) => 255 - Math.floor(i / 4));
  assert.equal(differenceHash(gradient), 'ffffffffffffffff');
  assert.equal(hamming('0000000000000000', 'ffffffffffffffff'), 64);
});
test('virtual windows cover every intersecting card while bounding the rendered set', () => {
  const items = Array.from({ length: 20000 }, (_, i) => ({
    width: 200 + (i % 97),
    height: 150 + (i % 311),
  }));
  for (const view of ['grid', 'masonry', 'justified', 'list']) {
    const grid = layout(items, 1100, 190, view, true);
    for (const top of [0, grid.height / 2, grid.height - 800]) {
      const visible = new Set(grid.visible(top, 800).map((t) => t.index));
      assert(visible.size > 0 && visible.size < 140);
      for (let i = 0; i < items.length; i++) {
        const t = grid.tile(i);
        if (t.y + t.h > top && t.y < top + 800) assert(visible.has(i));
        assert(t.x >= 0 && t.x + t.w <= 1100.0001);
      }
    }
    assert.deepEqual(layout([], 0, 180, view, false).visible(0, 100), []);
  }
});
test('names and source links cannot escape the intended destination', () => {
  assert.equal(sourceLink('javascript:alert(1)'), '');
  assert.equal(sourceLink('https://example.com'), 'https://example.com/');
  assert.equal(safeName('A/B:*?'), 'A_B___');
  assert.equal(safeName('CON'), '_CON');
  assert.equal(safeName('lpt2.photo'), '_lpt2.photo');
  assert.equal(safeName('.. '), '未命名');
  assert.equal(safeName('😀'.repeat(150)), '😀'.repeat(55));
  assert(Buffer.byteLength(safeName('画'.repeat(200))) <= 220);
  assert.equal(formatBytes(2048), '2.0 KB');
});

test('incremental ordering, filtered results and counts match a fresh index across edits', async () => {
  const { sortNames } = await import('../src/core/search.ts');
  const { applyChange } = await import('../src/core/model.ts');
  const c = newCatalog();
  const orderings = [
    { key: 'name', desc: false },
    { key: 'name', desc: true },
    { key: 'rating', desc: true },
    { key: 'created', desc: true },
  ];
  for (let i = 0; i < 470; i++) {
    const a = sample(i, {
      name: '素材 ' + (i % 17),
      created: now - (i % 8) * 86400000,
      rating: i % 6,
      tags: ['tag' + (i % 5)],
    });
    c.assets.set(a.id, a);
  }
  const idx = new SearchIndex(c.assets.values());
  let counts = new Counts(c, now);
  await idx.prepareNames(false, async (q) => sortNames(q));
  assert(idx.hasNames(false));
  for (const order of orderings) idx.query(emptyFilters, c, order);
  const changes = [
    { put: [sample(27, { name: '素材 555', tags: ['1'], favorite: true })] },
    { put: [{ ...c.assets.get(sample(11).id), removed: now }] },
    { put: [sample(499), sample(500), sample(501)] },
    { put: Array.from({ length: 54 }, (_, i) => sample(i + 100, { removed: i % 3 ? now : 0 })) },
    { put: [{ ...c.assets.get(sample(18).id), favorite: true }] },
    { remove: Array.from({ length: 35 }, (_, i) => sample(i + 2).id) },
    { put: Array.from({ length: 150 }, (_, i) => sample(i + 700, { tags: ['新增'] })) },
  ];
  for (const patch of changes) {
    counts = counts.update(c, patch, now);
    applyChange(c, patch);
    idx.update(patch.put, patch.remove);
    assert.deepEqual(counts.value, summarize(c, now));
    const fresh = new SearchIndex(c.assets.values());
    for (const order of orderings) {
      for (const filters of [
        emptyFilters,
        { ...emptyFilters, scope: 'starred' },
        { ...emptyFilters, text: '素材 1' },
      ]) {
        assert.deepEqual(idx.query(filters, c, order), fresh.query(filters, c, order));
      }
    }
  }
});

test('worker results for a renamed item are discarded before they can replace the current order', async () => {
  const { sortNames } = await import('../src/core/search.ts');
  const idx = new SearchIndex([one, two, three]);
  const ready = idx.prepareNames(true, async (data) => {
    idx.update([{ ...one, name: '最新' }]);
    return sortNames(data);
  });
  assert.equal(await ready, false);
  assert.equal(idx.hasNames(true), false);
});

test('drag selection intersects rendered cards and preserves the visible anchor on zoom', async () => {
  const { intersecting, anchoredTop } = await import('../src/core/layout.ts');
  const rows = Array.from({ length: 900 }, () => ({ width: 640, height: 480 }));
  const grid = layout(rows, 1000, 180, 'grid', true);
  const from = grid.tile(51),
    to = grid.tile(57);
  assert.deepEqual(
    intersecting(grid, {
      left: from.x + 10,
      top: from.y + 5,
      width: to.x - from.x + 20,
      height: to.y - from.y + 40,
    }),
    [51, 52, 56, 57],
  );
  assert.deepEqual(intersecting(grid, { left: from.x, top: from.y, width: 0, height: 300 }), []);
  const scaled = layout(rows, 1000, 245, 'masonry', true);
  const start = from.y - 45;
  const next = anchoredTop(grid, scaled, start, 600, 51);
  assert.equal(scaled.tile(51).y - next, 45);
});

test('queued reads skip discarded thumbnails and cap parallel disk requests', async () => {
  const { ReadQueue } = await import('../src/core/queue.ts');
  const queue = new ReadQueue(3);
  let active = 0,
    peak = 0,
    called = 0;
  const jobs = Array.from({ length: 60 }, (_, i) =>
    queue.run(
      () => i < 3 || i % 2 === 0,
      async () => {
        active++;
        called++;
        peak = Math.max(active, peak);
        await new Promise((resolve) => setImmediate(resolve));
        active--;
        return i;
      },
    ),
  );
  const results = await Promise.allSettled(jobs);
  assert.equal(peak, 3);
  assert.equal(called, 31);
  assert.equal(
    results.filter((j) => j.status === 'rejected' && j.reason.name === 'AbortError').length,
    29,
  );
});

test('preview warmup prioritizes the next image and limits total bytes and pixels', async () => {
  const { previewNeighbors } = await import('../src/core/media.ts');
  const prev = sample(1),
    current = sample(2),
    next = sample(3);
  assert.deepEqual(previewNeighbors([prev, current, next], 1), [next, prev]);
  assert.deepEqual(previewNeighbors([current], 0), []);
  assert.deepEqual(previewNeighbors([current, { ...next, ext: 'mp4' }], 0), []);
  assert.deepEqual(previewNeighbors([prev, current, { ...next, width: 6000, height: 4000 }], 1), [
    prev,
  ]);
  const large = { ...next, width: 3200, height: 3000 };
  assert.deepEqual(previewNeighbors([prev, current, large], 1), [large]);
  const bigFile = { ...next, size: 12 * 1024 * 1024 };
  assert.deepEqual(previewNeighbors([prev, current, bigFile], 1), [bigFile]);
});

test('bounded similarity ranking returns exactly the same 100 images as a stable full sort', () => {
  const c = newCatalog();
  for (let n = 0; n < 2200; n++) {
    const item = sample(n);
    item.fingerprint = item.id.slice(0, 16);
    item.colors = n % 41 ? ['#' + item.id.slice(16, 22)] : [];
    c.assets.set(item.id, item);
  }
  const items = [...c.assets.values()];
  const target = items[5];
  const score = (a) => {
    let d = 0;
    for (let i = 0; i < 16; i++)
      d += (parseInt(a.fingerprint[i], 16) ^ parseInt(target.fingerprint[i], 16))
        .toString(2)
        .replaceAll('0', '').length;
    return (
      d +
      0.4 *
        (a.colors.length ? Math.sqrt(distance(toLab(target.colors[0]), toLab(a.colors[0]))) : 20)
    );
  };
  const expected = items
    .filter((item) => item !== target)
    .map((item) => ({ item, value: score(item) }))
    .sort((a, b) => a.value - b.value)
    .slice(0, 100)
    .map((x) => x.item);
  const index = new SearchIndex(items);
  assert.deepEqual(index.query({ ...emptyFilters, similar: target.id }, c), expected);
});
