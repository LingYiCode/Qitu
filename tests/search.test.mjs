// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { emptyFilters, validateChange } from '../src/core/model.ts';
import { compileQuery } from '../src/core/query.ts';
import { toggleFilterTag, validRule } from '../src/core/rules.ts';
import { Library } from '../src/storage/library.ts';
import { FolderStore, MemoryStore } from '../src/storage/store.ts';
import { incoming, temporary } from './fixtures.mjs';

async function fixtures(store = new MemoryStore()) {
  const lib = new Library(store);
  await lib.ingest([
    incoming(
      10,
      {
        name: '海报 A',
        tags: ['夜色', '蓝色'],
        source: 'https://demo.local/a',
        note: 'New York',
        rating: 4,
        size: 1048576,
        created: +new Date(2026, 8, 5, 17),
      },
      ['设计', '夜景'],
    ),
    incoming(
      11,
      {
        name: '插画 B',
        tags: ['夜色'],
        note: '海报草案',
        rating: 5,
        created: +new Date(2026, 8, 7, 12),
      },
      ['设计'],
    ),
    incoming(
      12,
      {
        name: '插画 C',
        tags: ['夜色', '红色'],
        duration: 43,
        ext: 'mp4',
        rating: 1,
        created: +new Date(2026, 8, 8, 12),
      },
      ['备选'],
    ),
  ]);
  return lib;
}
function search(lib, f) {
  return lib.index
    .query({ ...emptyFilters, ...f }, lib.catalog, undefined, +new Date(2026, 8, 8, 18))
    .map((a) => a.name)
    .sort();
}
test('OR groups, implicit AND, quoted phrases, nested exclusions, literal punctuation and partial input', async () => {
  const lib = await fixtures();
  assert.deepEqual(search(lib, { text: '(海报 OR 插画) 夜色 -红色' }), ['插画 B', '海报 A']);
  assert.deepEqual(search(lib, { text: '（"New York" || (B OR 视频)） -红色' }), [
    '插画 B',
    '海报 A',
  ]);
  assert.deepEqual(search(lib, { text: '夜色 -(蓝色 OR 红色)' }), ['插画 B']);
  assert(compileQuery('"a || b" OR c').test('a || b'));
  assert(!compileQuery('"a || b" OR c').test('a'));
  assert(compileQuery('zzz OR red blue').test('zzz'));
  assert(!compileQuery('zzz OR red blue').test('red'));
  assert(compileQuery('pre-launch (night OR day)').test('pre-launch day'));
  for (const bad of [
    '(海报 OR',
    'a ) b',
    'a OR "b',
    '('.repeat(4000) + 'a',
    'x || '.repeat(220) + 'y',
  ])
    assert.doesNotThrow(() => compileQuery(bad).test?.('a'));
});
test('field limits and prefix reuse remain correct after a rename, trash and undo', async () => {
  const lib = await fixtures();
  assert.deepEqual(search(lib, { field: 'name', text: '海报' }), ['海报 A']);
  assert.deepEqual(search(lib, { field: 'note', text: '海报' }), ['插画 B']);
  assert.deepEqual(search(lib, { field: 'tags', text: '夜色' }), ['插画 B', '插画 C', '海报 A']);
  assert.deepEqual(search(lib, { field: 'source', text: 'DEMO.local' }), ['海报 A']);
  assert.deepEqual(search(lib, { text: '海报' }), ['插画 B', '海报 A']);
  const first = [...lib.catalog.assets.keys()][0];
  await lib.edit([first], '重命名', () => ({ name: '海报例子' }));
  assert.deepEqual(search(lib, { field: 'name', text: '海报例' }), ['海报例子']);
  await lib.trash([first]);
  assert.deepEqual(search(lib, { field: 'name', text: '海报例子' }), []);
  await lib.undo();
  assert.deepEqual(search(lib, { field: 'name', text: '海报例子' }), ['海报例子']);
});
test('tag set logic, exclusion and direct folder membership compose', async () => {
  const lib = await fixtures();
  const tags = ['蓝色', '红色'];
  assert.deepEqual(search(lib, { tags, tagMode: 'any' }), ['插画 C', '海报 A']);
  assert.deepEqual(search(lib, { tags }), []);
  assert.deepEqual(search(lib, { tags: ['夜色'], tagMode: 'exact' }), ['插画 B']);
  assert.deepEqual(search(lib, { tags, tagMode: 'any', omitTags: ['红色'] }), ['海报 A']);
  assert.deepEqual(toggleFilterTag({ ...emptyFilters, tags }, '蓝色', true), {
    tags: ['红色'],
    omitTags: ['蓝色'],
  });
  const folder = lib.catalog.folders[0].id;
  assert.deepEqual(search(lib, { scope: 'folder', folder }), ['插画 B', '海报 A']);
  assert.deepEqual(search(lib, { scope: 'folder', folder, direct: true }), ['插画 B']);
});
test('date and size boundaries, zero ratings, case folding and grouped persisted rules', async (t) => {
  const dir = await temporary(t);
  const lib = await fixtures(await FolderStore.open(dir));
  const rules = [
    { field: 'size', op: 'min', value: '1' },
    { field: 'note', op: 'empty', value: '' },
  ];
  const f = {
    ...emptyFilters,
    match: 'any',
    rules,
    tagMode: 'all',
    omitTags: ['红色'],
    field: 'tags',
    text: '夜色',
  };
  assert.deepEqual(search(lib, { rules }), []);
  assert.deepEqual(search(lib, { match: 'any', rules }), ['插画 C', '海报 A']);
  assert.deepEqual(search(lib, f), ['海报 A']);
  const check = (field, op, value) => search(lib, { rules: [{ field, op, value }] });
  assert.deepEqual(check('created', 'on', '2026-09-07'), ['插画 B']);
  assert.deepEqual(check('created', 'before', '2026-09-07'), ['海报 A']);
  assert.deepEqual(check('created', 'within', '1'), ['插画 C']);
  assert.deepEqual(check('duration', 'max', '43'), ['插画 C']);
  assert.deepEqual(check('note', 'begins', 'NEW'), ['海报 A']);
  assert.deepEqual(check('rating', 'min', '5'), ['插画 B']);
  assert.deepEqual(check('source', 'present', ''), ['海报 A']);
  await lib.saveSmart('选片', f);
  await lib.modifyTag('红色', '暖色');
  const reopened = new Library(await FolderStore.open(dir));
  const saved = reopened.catalog.smart[0].filters;
  assert.deepEqual(saved.omitTags, ['暖色']);
  assert.deepEqual(search(reopened, saved), ['海报 A']);
  await reopened.modifyTag('暖色', '');
  assert.deepEqual(reopened.catalog.smart[0].filters.omitTags, []);
});
test('legacy filters still load and invalid saved rules are rejected', () => {
  const { field, match, tagMode, direct, omitTags, rules, ...legacy } = emptyFilters;
  const assertFilters = (filters) =>
    validateChange({ smart: [{ name: 'A', id: 'saved', filters }] });
  assert.doesNotThrow(() => assertFilters(legacy));
  for (const rule of [
    { field: 'source', op: 'min', value: '5' },
    { field: 'created', op: 'on', value: '2025-02-29' },
    { field: 'size', op: 'min', value: '-1' },
    { field: '__proto__', op: 'empty', value: '' },
  ]) {
    assert(!validRule(rule));
    assert.throws(() => assertFilters({ ...legacy, rules: [rule] }));
  }
  assert.throws(() => assertFilters({ ...legacy, tagMode: 'broken' }));
});
