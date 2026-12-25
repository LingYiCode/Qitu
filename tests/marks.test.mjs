// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { localPoint, regionBetween, revealRegion } from '../src/core/marks.ts';
import { emptyFilters, validateChange } from '../src/core/model.ts';
import { Library } from '../src/storage/library.ts';
import { FolderStore, MemoryStore } from '../src/storage/store.ts';
import { incoming, sample, temporary } from './fixtures.mjs';

const region = { x: 0.25, y: 0.5, width: 0.5, height: 0.25 };
const area = { id: '', kind: 'area', text: '留白与光影', region };
const time = { id: '', kind: 'time', text: '转场', time: 13.5 };

test('reverse dragging on a scaled canvas yields clamped image-relative coordinates', () => {
  const box = { left: -300, top: 25, width: 2000, height: 600 };
  const start = localPoint(1200, 475, box);
  const end = localPoint(200, 325, box);
  assert.deepEqual(regionBetween(start, end), region);
  assert.deepEqual(regionBetween(end, start), region);
  assert.deepEqual(localPoint(-700, 850, box), { x: 0, y: 1 });
  assert.deepEqual(revealRegion(region, 1000, 500, 1000, 500), { x: 0, y: -100, scale: 1.6 });
});

test('area and time marks survive a disk round trip, find by text, edit and undo', async (t) => {
  const dir = await temporary(t);
  const lib = new Library(await FolderStore.open(dir));
  const image = incoming(61);
  const movie = incoming(62, { ext: 'webm', duration: 30 });
  await lib.ingest([image, movie]);
  const text = async () => (await lib.read(lib.get(image.id))).text();
  const original = await text();
  await Promise.all([
    lib.saveMark(image.id, area),
    lib.saveMark(movie.id, time),
    lib.saveMark(movie.id, { ...time, time: 4.5, text: '日落' }),
  ]);
  const query = (l, term, field = 'all') =>
    l.index.query({ ...emptyFilters, text: term, field }, l.catalog).map((a) => a.id);
  assert.deepEqual(query(lib, '留白'), [image.id]);
  assert.deepEqual(query(lib, '留白', 'note'), []);
  assert.deepEqual(query(lib, '留白', 'marks'), [image.id]);
  assert.deepEqual(
    lib.get(movie.id).marks.map((m) => m.time),
    [4.5, 13.5],
  );
  const mark = lib.get(image.id).marks[0];
  await lib.saveMark(image.id, { ...mark, text: '修改高光' });
  assert.deepEqual(query(lib, '留白'), []);
  assert.deepEqual(query(lib, '修改高光', 'marks'), [image.id]);
  await lib.removeMark(image.id, mark.id);
  assert.deepEqual(query(lib, '修改高光'), []);
  await lib.undo();
  await lib.undo();
  assert.deepEqual(query(lib, '留白'), [image.id]);
  assert.equal(await text(), original);
  const reopened = new Library(await FolderStore.open(dir));
  assert.deepEqual(query(reopened, '转场', 'marks'), [movie.id]);
  assert.deepEqual(reopened.get(image.id).marks, [mark]);
  assert.deepEqual(
    reopened.index.query(
      { ...emptyFilters, rules: [{ field: 'marks', op: 'present', value: '' }] },
      reopened.catalog,
    ).length,
    2,
  );
});

test('reject out-of-bounds regions, duplicate IDs, invalid timestamps and mismatched media', async () => {
  const valid = { ...area, id: 'id' };
  for (const marks of [
    [valid, valid],
    [{ ...valid, text: ' ' }],
    [{ ...valid, region: { ...region, x: 0.6 } }],
    [{ ...valid, region: { ...region, y: NaN } }],
    [{ ...valid, region: { ...region, width: 0 } }],
    [{ ...time, id: 'time' }],
  ]) {
    assert.throws(() => validateChange({ put: [sample(1, { marks })] }));
  }
  const lib = new Library(new MemoryStore());
  const movie = incoming(33, { ext: 'mp4', duration: 12 });
  await lib.ingest([movie]);
  for (const m of [time, { ...time, time: -1 }, area])
    await assert.rejects(lib.saveMark(movie.id, m));
  assert.equal(lib.get(movie.id).marks, undefined);
  await lib.saveMark(movie.id, { ...time, time: 0 });
  assert.equal(lib.get(movie.id).marks.length, 1);
});
