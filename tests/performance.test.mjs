// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { distance, toLab } from '../src/core/color.ts';
import { emptyFilters, newCatalog } from '../src/core/model.ts';
import { defaultOrder, SearchIndex } from '../src/core/search.ts';
import { sample } from './fixtures.mjs';

function fixture() {
  const catalog = newCatalog();
  catalog.folders = [
    { id: 'a', name: '甲', parent: '' },
    { id: 'b', name: '乙', parent: 'a' },
  ];
  const rows = Array.from({ length: 4321 }, (_, i) => {
    const name = ['山海日落', '雲彩', 'ＡＲＴ Station', 'MOCKUP', 'e\u0301tude', '𠀀 Test'][i % 6];
    const item = sample(i, {
      name: name + ' ' + i,
      tags: i % 5 ? [i % 3 ? '控制台' : 'Photo', '类别 ' + (i % 53)] : [],
      source: 'https://assets.local/' + i,
      note: i % 7 ? '' : 'a'.repeat(450) + '很长的备注',
      removed: i % 23 === 0 ? 1 : 0,
      rating: i % 6,
      folders: i % 3 ? ['b'] : [],
      favorite: i % 4 === 0,
    });
    item.fingerprint = item.id.slice(0, 16);
    item.colors = i % 7 ? ['#' + item.id.slice(16, 22), '#33aa11'] : [];
    catalog.assets.set(item.id, item);
    return item;
  });
  const cold = new SearchIndex(rows, null);
  const hot = new SearchIndex(rows, null);
  function compare(filters, order = defaultOrder) {
    const run = (index) =>
      index.query({ ...emptyFilters, ...filters }, catalog, order, 1777777777777).map((a) => a.id);
    assert.deepEqual(run(hot), run(cold), JSON.stringify({ filters, order }));
  }
  function prepare(order = defaultOrder) {
    hot.query(emptyFilters, catalog, order);
    for (let i = 0; i < 30; i++) if (hot.warm(order)) return;
    assert.fail('Expected bounded work to complete');
  }
  function update(put, remove = []) {
    hot.update(put, remove);
    cold.update(put, remove);
    for (const a of put) catalog.assets.set(a.id, a);
    for (const id of remove) catalog.assets.delete(id);
  }
  return { hot, rows, catalog, compare, prepare, update };
}

test('idle signatures retain literal matches, long text, all fields and uncommon tags', () => {
  const { hot, prepare, compare } = fixture();
  assert(hot.canWarm);
  const byName = { key: 'name', desc: false };
  assert.equal(hot.warm(byName), true);
  assert.equal(hot.hasNames(false), false);
  prepare();
  for (const text of [
    '山',
    '山海',
    '山海日落',
    '山海日落图',
    'ＡＲＴ',
    'mockup',
    'éT',
    '𠀀',
    '控制台',
    '很长的备注',
    '"a very long phrase that is absent"',
    '(雲彩 OR 𠀀) -控制台',
  ])
    compare({ text });
  for (const [field, text] of [
    ['tags', 'PHOTO'],
    ['source', 'assets.local'],
    ['name', 'art'],
    ['note', '很长'],
    ['marks', '没有'],
  ])
    compare({ field, text });
  for (const scope of ['all', 'starred', 'loose', 'untagged', 'trash', 'recent', 'folder']) {
    compare({ scope, rating: 3, folder: 'a' });
    compare({ scope, tags: ['控制台'], rating: 2, folder: 'b', color: '#33aa11' });
  }
  for (const tagMode of ['any', 'all', 'exact']) {
    for (const tags of [
      ['控制台'],
      ['Photo', '类别 1'],
      ['Photo', '类别 50'],
      ['类别 48', '未知'],
    ]) {
      compare({ tags, tagMode });
      compare({ tags, tagMode, text: '-mockup', rating: 2, minWidth: 800 });
    }
  }
  for (let i = 0; i < 53; i++) compare({ tags: ['类别 ' + i] });
});

test('queries between idle slices finish the visual tail and never publish stale order or metadata', () => {
  const { rows, hot, compare, prepare, update } = fixture();
  const seed = rows[4220].id;
  compare({});
  assert.equal(hot.warm(), false);
  compare({ text: 'mockup' });
  update([{ ...rows[11], name: '新名字', tags: ['新标签'], rating: 5 }]);
  for (let i = 0; i < 5; i++) assert.equal(hot.warm(), false);
  compare({ similar: seed, tags: ['Photo'] });
  compare({ similar: seed });
  compare({ text: '新名字' });
  compare({ tags: ['新标签'], rating: 5 });
  update([
    { ...rows[15], removed: 1 },
    { ...rows[16], favorite: true, name: '另一项', tags: [], rating: 4 },
  ]);
  compare({ text: '另一项' });
  compare({ scope: 'starred', rating: 4 });
  compare({ scope: 'untagged' });
  compare({ similar: seed });
  update([{ ...rows[17], colors: ['#ffffff'], fingerprint: '0000000000000000' }]);
  prepare();
  compare({ similar: seed });
  const byName = { key: 'name', desc: false };
  prepare(byName);
  compare({ text: 'art' }, byName);
  update([{ ...rows[6], name: 'ZZZ-末尾' }, sample(5400, { name: '新增' })], [rows[7].id]);
  compare({ similar: seed }, byName);
  prepare(byName);
  compare({ text: '新增' }, byName);
  compare({ text: '山' }, byName);
  for (const key of ['rating', 'area', 'size', 'created', 'modified']) prepare({ key, desc: true });
  compare({ similar: seed }, byName);
  compare({ text: '另一项' });
  const tiny = new SearchIndex(rows.slice(0, 100));
  assert(!tiny.canWarm);
  assert(tiny.warm());
});

test('packed palettes match full precision scans across interrupted warmup, edits and sorts', () => {
  const { catalog, hot, rows, compare, prepare, update } = fixture();
  const blue = '#5348fc';
  const near = '#5377fa';
  const boundary = Math.sqrt(distance(toLab(blue), toLab(near)));
  const six = ['#003387', '#703312', '#cd6677', '#6aa7ca', '#dedede', blue];
  const long = [...Array(700).fill('#000000'), blue];
  update([
    { ...rows[1], colors: [blue] },
    { ...rows[511], colors: six },
    { ...rows[512], colors: [near] },
    { ...rows[1024], colors: long },
  ]);
  function check(tolerance, filters = {}, order = defaultOrder) {
    const point = toLab(blue);
    const options = { ...emptyFilters, ...filters };
    const expected = hot
      .query(options, catalog, order)
      .filter((item) =>
        item.colors.some((c) => distance(point, toLab(c)) <= tolerance * tolerance),
      );
    const actual = hot.query({ ...options, color: blue, tolerance }, catalog, order);
    assert.deepEqual(
      actual.map((a) => a.id),
      expected.map((a) => a.id),
    );
    return actual.length;
  }
  check(0, { rating: 1 });
  for (let i = 0; i < 10; i++) assert.equal(hot.warm(), false);
  check(0, { tags: ['Photo'] });
  assert.equal(check(0), 3);
  prepare();
  for (const tolerance of [boundary - 1e-9, boundary, boundary + 1e-9, 20]) check(tolerance);
  compare({ similar: rows[11].id, color: blue, tolerance: 29 });
  update([
    { ...rows[1], colors: [], removed: 2 },
    { ...rows[511], colors: [near] },
    { ...rows[512], colors: [blue] },
  ]);
  prepare();
  assert.equal(check(0), 2);
  check(0, { scope: 'starred' });
  compare({ similar: rows[512].id, color: blue, tolerance: 30 });
  const sorted = { key: 'rating', desc: false };
  prepare(sorted);
  check(9, {}, sorted);
  update([sample(10000, { colors: six })], [rows[1024].id]);
  check(0, { rating: 2 }, sorted);
  assert.equal(check(0), 2);
  prepare();
  check(19);
});
