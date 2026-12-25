// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renameOne, renamePlan } from '../src/core/rename.ts';
import { Library } from '../src/storage/library.ts';
import { MemoryStore } from '../src/storage/store.ts';
import { incoming, sample } from './fixtures.mjs';

const spec = { mode: 'format', pattern: '%D-%NNN-*-%T', start: 8 };
test('number templates, date styles, percent escape and replacement text are literal', () => {
  const item = sample(10, {
    name: '稿件-稿件',
    tags: ['绿', '海报'],
    created: +new Date(2025, 3, 6, 9),
  });
  assert.equal(renameOne(item, spec, 2), '2025-04-06-010-稿件-稿件-绿-海报');
  assert.equal(
    renameOne(item, { ...spec, pattern: '%%N %DD / %DDD / %N / ＊' }, 1),
    '%N 04-06 / Apr 06, 2025 / 9 / 稿件-稿件',
  );
  assert.equal(renameOne(item, { mode: 'replace', find: '稿件', replacement: '$&' }, 0), '$&-$&');
});
test('preview reports duplicate names, skips unchanged entries, refuses empty output and supports cancellation', async () => {
  const items = [sample(1), sample(2), sample(3, { ext: 'jpg' })];
  const info = await renamePlan(items, { ...spec, pattern: '同名' });
  assert.equal(info.collisions, 1);
  const one = await renamePlan(items, { mode: 'replace', find: '1', replacement: '一' });
  assert.equal(one.changes.size, 1);
  const empty = await renamePlan(items, { ...spec, pattern: '%T' });
  assert(empty.error);
  assert((await renamePlan(items, { ...spec, start: 0.5 })).error);
  const controller = new AbortController();
  const task = renamePlan(Array(5000).fill(items[0]), spec, controller.signal);
  controller.abort();
  await assert.rejects(task, { name: 'AbortError' });
});
test('rename validates the entire preview before commit and uses one undo operation', async () => {
  const lib = new Library(new MemoryStore());
  const list = [incoming(13), incoming(14), incoming(15)];
  await lib.ingest(list);
  const items = list.map((x) => lib.get(x.id));
  const plan = await renamePlan(items, { ...spec, pattern: '装帧-%NNN' });
  await lib.renameMany(plan.changes);
  assert.deepEqual(
    items.map((i) => lib.get(i.id).name),
    ['装帧-008', '装帧-009', '装帧-010'],
  );
  await lib.undo();
  assert.deepEqual(
    items.map((i) => lib.get(i.id)),
    items,
  );
  await lib.edit([items[2].id], '单改', () => ({ name: '新标题' }));
  await assert.rejects(lib.renameMany(plan.changes), /已变动/);
  assert.equal(lib.get(items[0].id).name, items[0].name);
  assert.equal(lib.get(items[2].id).name, '新标题');
});
