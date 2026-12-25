// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { incoming, temporary } from './fixtures.mjs';
import { Library } from '../src/storage/library.ts';
import { FolderStore, MemoryStore } from '../src/storage/store.ts';
import { emptyFilters } from '../src/core/model.ts';

const mark = (text) => ({
  id: 'same-id',
  text,
  kind: 'area',
  region: { x: 0.1, y: 0.6, width: 0.25, height: 0.2 },
});
async function examples(store = new MemoryStore()) {
  const lib = new Library(store);
  const data = [
    incoming(
      31,
      {
        name: '夜雾',
        tags: ['原稿', 'RGB'],
        note: '选用',
        source: 'https://example.test/31',
        rating: 1,
        marks: [mark('留白')],
      },
      ['方案'],
    ),
    incoming(
      32,
      {
        name: '夜雾裁切',
        tags: ['印刷', 'rgb'],
        note: '改亮度',
        source: 'https://example.test/32',
        rating: 5,
        favorite: true,
        marks: [mark('校正暗部')],
      },
      ['印刷稿'],
    ),
    incoming(
      33,
      {
        name: '夜雾缩略',
        tags: ['缩略'],
        note: '选用',
        source: 'https://example.test/32',
        rating: 3,
      },
      ['方案'],
    ),
    incoming(34, { name: '不处理', tags: ['未选'] }),
    incoming(35, { name: '视频', ext: 'webm', duration: 5 }),
  ];
  await lib.ingest(data);
  return { lib, items: data.map((d) => lib.get(d.id)) };
}

test('merge moves only checked images to trash, preserving notes, sources and original coordinates on disk', async (t) => {
  const directory = await temporary(t);
  const { lib, items } = await examples(await FolderStore.open(directory));
  const [keep, crop, thumb, untouched] = items;
  const revision = lib.snapshot();
  await lib.mergeImages(keep, [crop, thumb]);
  assert.equal(lib.snapshot(), revision + 1);
  assert.equal(lib.summary.total, 3);
  assert.equal(lib.summary.trash, 2);
  assert.equal(lib.get(untouched.id), untouched);
  const merged = lib.get(keep.id);
  assert.equal(merged.name, keep.name);
  assert.equal(merged.ext, keep.ext);
  assert.equal(merged.source, keep.source);
  assert.deepEqual(merged.marks, keep.marks);
  assert.deepEqual(merged.tags, ['原稿', 'RGB', '印刷', '缩略']);
  assert.deepEqual(merged.folders, [...keep.folders, ...crop.folders]);
  assert.equal(merged.rating, 5);
  assert.equal(merged.favorite, true);
  assert.equal(
    merged.note,
    '选用\n\n改亮度\n\n夜雾裁切.png · 标注\n校正暗部\n\nhttps://example.test/32',
  );
  assert.deepEqual(lib.index.query({ ...emptyFilters, text: '校正暗部' }, lib.catalog), [merged]);
  const reopened = new Library(await FolderStore.open(directory));
  assert.deepEqual(reopened.get(keep.id), merged);
  assert.equal(reopened.summary.trash, 2);
  for (const item of [crop, thumb]) {
    const removed = reopened.get(item.id);
    assert(removed.removed > 0);
    assert.deepEqual({ ...removed, removed: 0, modified: item.modified }, item);
  }
  for (const [i, item] of items.entries()) {
    assert.equal(await (await reopened.read(item)).text(), 'qitu-' + (31 + i));
    assert.equal(await (await reopened.read(item, true)).text(), 'tn-' + (31 + i));
  }
  assert.equal(await lib.undo(lib.snapshot()), '合并相似图片');
  assert.equal(lib.summary.trash, 0);
  assert.equal(lib.undoLabel, undefined);
  const restored = new Library(await FolderStore.open(directory));
  for (const item of items) assert.deepEqual(restored.get(item.id), item);
});

test('merge rejects invalid, repeated, removed, or stale selections inside the single-write queue', async () => {
  const {
    lib,
    items: [keep, other, third, , video],
  } = await examples();
  for (const batch of [[], [keep], [video], [other, video], [other, other], [{ ...other }]]) {
    await assert.rejects(lib.mergeImages(keep, batch));
  }
  assert.equal(lib.summary.trash, 0);
  assert.equal(lib.undoLabel, undefined);
  const pending = lib.edit([other.id], '改名', () => ({ name: '最近更新' }));
  const merge = lib.mergeImages(keep, [third, other]);
  await pending;
  await assert.rejects(merge, /已变动/);
  assert.equal(lib.get(other.id).name, '最近更新');
  assert.equal(lib.get(keep.id), keep);
  assert.equal(lib.get(third.id), third);
  await lib.trash([other.id], true);
  await assert.rejects(lib.mergeImages(keep, [lib.get(other.id)]));
  await assert.rejects(lib.mergeImages(lib.get(other.id), [keep]));
  assert.equal(lib.summary.trash, 1);
});

test('merge failure rolls back, falls back to a secondary source and never undoes a later edit', async () => {
  const {
    lib,
    items: [, crop, , keep],
  } = await examples();
  const persist = lib.store.persist.bind(lib.store);
  lib.store.persist = async () => {
    throw new Error('Disk busy');
  };
  await assert.rejects(lib.mergeImages(keep, [crop]), /Disk busy/);
  assert.equal(lib.get(crop.id), crop);
  assert.equal(lib.get(keep.id), keep);
  assert.equal(lib.summary.trash, 0);
  assert.equal(lib.undoLabel, undefined);
  lib.store.persist = persist;
  await lib.mergeImages(keep, [crop]);
  assert.equal(lib.get(keep.id).source, crop.source);
  assert.equal(lib.get(keep.id).marks, undefined);
  const revision = lib.snapshot();
  await lib.tag([keep.id], ['更多']);
  await assert.rejects(lib.undo(revision), /已变动/);
  assert(lib.get(keep.id).tags.includes('更多'));
  assert.equal(lib.summary.trash, 1);
  await lib.undo();
  await lib.undo();
  assert.equal(lib.get(keep.id), keep);
  assert.equal(lib.get(crop.id), crop);
});
