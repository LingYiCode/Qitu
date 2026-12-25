// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { writeFile, readFile, readdir, rename } from 'node:fs/promises';
import { join } from 'node:path';
import { FolderStore, MemoryStore, mediaName } from '../src/storage/store.ts';
import { Library } from '../src/storage/library.ts';
import { exportTo } from '../src/storage/export.ts';
import { emptyFilters, validateChange } from '../src/core/model.ts';
import { incoming, temporary, sample } from './fixtures.mjs';

const open = async (dir) => new Library(await FolderStore.open(dir));
test('batch export preserves existing files, numbers duplicates and stops between files', async (t) => {
  const dir = await temporary(t);
  const lib = new Library(new MemoryStore());
  const batch = Array.from({ length: 50 }, (_, i) => incoming(i, { name: '参考图' }));
  const items = batch.map((x) => x.asset);
  await lib.ingest(batch);
  await writeFile(join(dir.path, '参考图.png'), 'already present');
  await writeFile(join(dir.path, '参考图 (2).png'), 'also present');
  let reads = 0;
  const openFile = dir.getFileHandle.bind(dir);
  dir.getFileHandle = (...args) => {
    reads++;
    return openFile(...args);
  };
  const controller = new AbortController();
  const result = await exportTo(lib, items, dir, controller.signal, (n) => {
    if (n === 20) controller.abort();
  });
  assert.equal(result, 20);
  assert.equal(reads, 42);
  assert.equal((await readdir(dir.path)).length, 22);
  assert.equal(await readFile(join(dir.path, '参考图.png'), 'utf8'), 'already present');
  assert.equal(await readFile(join(dir.path, '参考图 (2).png'), 'utf8'), 'also present');
  assert.equal(await readFile(join(dir.path, '参考图 (3).png'), 'utf8'), 'qitu-0');
  assert.equal(await readFile(join(dir.path, '参考图 (22).png'), 'utf8'), 'qitu-19');
  assert.equal(lib.catalog.assets.size, 50);
});
test('folder imports deduplicate originals and restore the entire hierarchy', async (t) => {
  const dir = await temporary(t);
  const library = await open(dir);
  const img = incoming(1, {}, ['设计', '界面']);
  const duplicate = incoming(1, {}, ['灵感']);
  const result = await library.ingest([img, duplicate], '', ['参考']);
  assert.deepEqual(result, { added: 1, restored: 0, duplicates: 1 });
  const item = library.get(img.id);
  assert.equal(item.folders.length, 2);
  assert.equal(library.catalog.folders.length, 3);
  await library.tag([img.id], ['参考', 'CSS', 'css']);
  await library.saveSmart('界面', { ...emptyFilters, tags: ['参考'] });
  const copy = await open(await dir.getDirectoryHandle('Qitu.library'));
  assert.equal(copy.catalog.assets.size, 1);
  assert.deepEqual(copy.get(img.id).tags, ['参考', 'CSS']);
  assert.equal(copy.catalog.smart[0].name, '界面');
  assert.equal(await (await copy.read(item, true)).text(), 'tn-1');
  assert.equal(await (await copy.read(item)).text(), 'qitu-1');
  assert.equal((await copy.ingest([{ id: img.id, path: [] }])).duplicates, 1);
});

test('soft deletion, undo, import from trash, explicit purge, and reopen', async (t) => {
  const dir = await temporary(t);
  const lib = await open(dir);
  const item = incoming(1),
    keep = incoming(2);
  await lib.ingest([item, keep]);
  await lib.trash([item.id]);
  assert(lib.get(item.id).removed > 0);
  await lib.undo();
  assert.equal(lib.get(item.id).removed, 0);
  await lib.trash([item.id]);
  assert.equal((await lib.ingest([item])).restored, 1);
  await lib.trash([item.id]);
  await lib.purge([item.id, keep.id]);
  assert.equal(lib.undoLabel, undefined);
  const next = await open(dir);
  assert(!next.get(item.id));
  assert(next.get(keep.id));
  await assert.rejects(next.read(item.asset), { name: 'NotFoundError' });
  await assert.rejects(next.read(item.asset, true), { name: 'NotFoundError' });
  assert.equal(await (await next.read(keep.asset)).text(), 'qitu-2');
});

test('queued edits compose, failed metadata commits leave previous data intact', async (t) => {
  const dir = await temporary(t);
  const lib = await open(dir),
    a = incoming(3);
  await lib.ingest([a]);
  await Promise.all([lib.tag([a.id], ['UI']), lib.tag([a.id], ['WEB'])]);
  assert.deepEqual(lib.get(a.id).tags, ['UI', 'WEB']);
  dir.options.fail = (path) => path.includes('delta-');
  await assert.rejects(lib.trash([a.id]), /Simulated/);
  assert.equal(lib.get(a.id).removed, 0);
  assert.equal((await open(dir)).get(a.id).removed, 0);
  dir.options.fail = null;
  await lib.edit([a.id], '评分', () => ({ rating: 4 }));
  assert.equal((await open(dir)).get(a.id).rating, 4);
  dir.options.fail = (path) => path.includes('thumbnails');
  await assert.rejects(lib.ingest([incoming(4)]), /Simulated/);
  assert.equal((await open(dir)).catalog.assets.size, 1);
  dir.options.fail = null;
  await lib.ingest([incoming(4)]);
  assert.equal((await open(dir)).catalog.assets.size, 2);
});

test('a bad last batch cannot publish partial edits or overtake queued undo', async () => {
  const store = new MemoryStore();
  for (let i = 0; i < 8193; i++) {
    const item = sample(i);
    store.initial.assets.set(item.id, item);
  }
  const lib = await Library.open(store);
  const ids = [...lib.catalog.assets.keys()];
  const filters = { ...emptyFilters, scope: 'starred' };
  const before = [],
    after = [],
    saving = [];
  const read = () => {
    const hits = lib.index.query(filters, lib.catalog);
    assert.equal(hits.length, lib.summary.starred);
    assert.equal(lib.get(ids.at(-1)).favorite, hits.length === ids.length);
    return hits.length;
  };
  store.persist = async ({ put }) => {
    assert.equal(put.length, ids.length);
    before.push(read());
    return 0;
  };
  lib.subscribe(() => after.push(read()));
  lib.watchSaving((busy) => saving.push(busy));
  const invalid = lib.edit(ids, '无效评分', (_, i) => ({ rating: i === ids.length - 1 ? 6 : 3 }));
  const edit = lib.edit(ids, '收藏', () => ({ favorite: true }));
  const undo = lib.undo();
  await assert.rejects(invalid, /索引格式错误/);
  await edit;
  assert.equal(await undo, '收藏');
  assert.deepEqual(before, [0, ids.length]);
  assert.deepEqual(after, [ids.length, 0]);
  assert.deepEqual(saving, [false, true, false]);
  assert.equal(lib.snapshot(), 2);
  assert.equal(lib.get(ids[0]).rating, 0);
});

test('stale tabs must reopen instead of replacing newer records', async (t) => {
  const dir = await temporary(t);
  const a = await open(dir),
    b = await open(dir);
  await a.ingest([incoming(1)]);
  await assert.rejects(b.ingest([incoming(2)]), /其他窗口/);
  assert.equal((await open(dir)).catalog.assets.size, 1);
});

test('a failed purge does not hide an ordinary change at the same revision', async (t) => {
  const dir = await temporary(t);
  const lib = await open(dir);
  const img = incoming(6);
  await lib.ingest([img]);
  await lib.trash([img.id]);
  dir.options.fail = (path) => path.includes('full-');
  await assert.rejects(lib.purge([img.id]), /Simulated/);
  assert.equal(await (await lib.read(img.asset)).text(), 'qitu-6');
  dir.options.fail = null;
  await lib.trash([img.id], false);
  await lib.tag([img.id], ['保留']);
  const reopened = await open(dir);
  assert.equal(reopened.get(img.id).removed, 0);
  assert.deepEqual(reopened.get(img.id).tags, ['保留']);
  const index = join(dir.path, 'Qitu.library', 'index');
  const duplicate = await readFile(join(index, 'delta-0000000003.json'));
  await writeFile(join(index, 'full-0000000003.json'), duplicate);
  await assert.rejects(open(dir), /重复的索引/);
});

test('temporary libraries protect folders, smart searches and imported files when switching', async () => {
  const lib = new Library(new MemoryStore());
  assert.equal(lib.needsBackup, false);
  await lib.addFolder('只有文件夹');
  assert.equal(lib.needsBackup, true);
  await lib.undo();
  assert.equal(lib.needsBackup, false);
  await lib.saveSmart('星标', { ...emptyFilters, rating: 5 });
  assert.equal(lib.needsBackup, true);
  await lib.undo();
  await lib.ingest([incoming(17)]);
  assert.equal(lib.needsBackup, true);
  const demo = new Library(new MemoryStore(true));
  await demo.ingest([incoming(17)]);
  assert.equal(demo.needsBackup, false);
});

test('folder changes do not delete original files and can be undone', async () => {
  const lib = new Library(new MemoryStore());
  const a = incoming(1);
  const parent = await lib.addFolder('主文件夹');
  const child = await lib.addFolder('插画', parent.id);
  await assert.rejects(lib.updateFolder(parent.id, '主文件夹', child.id), /子文件夹/);
  await lib.ingest([a], child.id);
  await lib.saveSmart('今天', { ...emptyFilters, scope: 'folder', folder: child.id });
  await lib.removeFolder(parent.id);
  assert.deepEqual(lib.get(a.id).folders, []);
  assert.equal(lib.catalog.smart.length, 0);
  assert.equal(await (await lib.read(a.asset)).text(), 'qitu-1');
  await lib.undo();
  assert.deepEqual(lib.get(a.id).folders, [child.id]);
  assert.equal(lib.catalog.smart.length, 1);
});

test('checkpoint compaction and ordered replay survive restart', async (t) => {
  const dir = await temporary(t);
  const l = await open(dir),
    a = incoming(5);
  await l.ingest([a]);
  for (let i = 1; i <= 65; i++) await l.edit([a.id], '笔记', () => ({ note: String(i) }));
  assert.equal((await open(dir)).get(a.id).note, '65');
  const files = await readdir(join(dir.path, 'Qitu.library', 'index'));
  assert.equal(files.length, 3);
  assert(files.some((file) => file.startsWith('full-')));
});

test('large checkpoints stay atomic, readable as v1 JSON and validate every replay batch', async (t) => {
  const dir = await temporary(t);
  await open(dir);
  const index = join(dir.path, 'Qitu.library', 'index');
  const rows = Array.from({ length: 4259 }, (_, i) =>
    sample(i, { note: '换行\n引号 " 和括号 ]} ' + i }),
  );
  const change = {
    put: rows,
    folders: [{ id: 'f', parent: '', name: '样本' }],
    smart: [{ id: 's', name: '全部', filters: emptyFilters }],
  };
  await writeFile(join(index, 'full-0000000063.json'), JSON.stringify({ rev: 63, change }));
  const lib = await open(dir);
  const edge = [rows[2047].id, rows[2048].id, rows.at(-1).id];
  const save = () => lib.edit(edge, '备注', () => ({ note: '新备注' }));
  dir.options.failWrite = (path, part) => path.includes('full-0000000064') && part === 1;
  await assert.rejects(save(), /failure/);
  assert.equal((await open(dir)).get(edge[0]).note, rows[2047].note);
  dir.options.failWrite = undefined;
  await save();
  const full = JSON.parse(await readFile(join(index, 'full-0000000064.json'), 'utf8'));
  assert.deepEqual(full, { rev: 64, change: { ...change, put: [...lib.catalog.assets.values()] } });
  await lib.edit(
    rows.map((a) => a.id),
    '收藏',
    () => ({ favorite: true }),
  );
  const file = join(index, 'delta-0000000065.json');
  const delta = JSON.parse(await readFile(file, 'utf8'));
  assert.deepEqual(delta, { rev: 65, change: { put: [...lib.catalog.assets.values()] } });
  assert.equal((await open(dir)).get(edge[2]).favorite, true);
  delta.change.put.at(-1).id = 'invalid';
  await writeFile(file, JSON.stringify(delta));
  await assert.rejects(open(dir), /索引格式错误/);
});

test('large v1 records preserve JSON boundaries, repeated keys and nested notes', async (t) => {
  const dir = await temporary(t);
  await open(dir);
  const file = join(dir.path, 'Qitu.library', 'index', 'full-0000000001.json');
  const note = '中'.repeat(265000);
  const mark = {
    kind: 'area',
    text: '引号 " 与换行\n',
    region: { x: 0, y: 0, width: 1, height: 1 },
  };
  const row = sample(1, { note });
  const last = sample(2, { note });
  const record = (first) => ({ rev: 1, change: { put: [first, last], folders: [], smart: [] } });
  const compact = JSON.stringify(record(row));
  for (const raw of [
    compact,
    JSON.stringify(record({ ...row, note: note + '},{"转义"' })),
    JSON.stringify(
      record({
        ...row,
        marks: [
          { ...mark, id: 'a' },
          { ...mark, id: 'b' },
        ],
      }),
    ),
    JSON.stringify(record(row), null, 2),
    compact.slice(0, -2) + ',"put":[]}}',
    compact.slice(0, -1) + ',"change":{"put":[],"folders":[],"smart":[]}}',
  ]) {
    assert(Buffer.byteLength(raw) > 1536 * 1024);
    await writeFile(file, raw);
    assert.deepEqual([...(await open(dir)).catalog.assets.values()], JSON.parse(raw).change.put);
  }
  await writeFile(file, compact.slice(0, -1));
  await assert.rejects(open(dir), SyntaxError);
});

test('copy is lossless and refuses to merge into a nonempty library', async (t) => {
  const from = new Library(new MemoryStore());
  const to = await open(await temporary(t));
  const img = incoming(12, { rating: 5, note: 'hello' }, ['图案']);
  await from.ingest([img]);
  await from.saveSmart('五星', { ...emptyFilters, rating: 5 });
  await from.copyTo(to, () => {});
  assert.deepEqual(to.get(img.id), from.get(img.id));
  assert.equal(to.catalog.smart.length, 1);
  assert.equal(await (await to.read(img.asset)).text(), 'qitu-12');
  await assert.rejects(
    from.copyTo(to, () => {}),
    /空目录/,
  );
});

test('malformed data and unrelated existing files are protected', async (t) => {
  const dir = await temporary(t);
  const child = await dir.getDirectoryHandle('Qitu.library', { create: true });
  await writeFile(join(child.path, 'personal.txt'), 'safe');
  await assert.rejects(open(dir), /已有其他内容/);
  assert.equal(await readFile(join(child.path, 'personal.txt'), 'utf8'), 'safe');
  assert.throws(() => mediaName(sample(1, { id: '../../test' }), false));
  assert.throws(() => validateChange({ put: [sample(1, { ext: 'exe' })] }));
  assert.throws(() => validateChange({ folders: [{ id: 'a', name: '循环', parent: 'a' }] }));
  assert.throws(() => validateChange({ remove: ['../'] }));
});

test('opening a foreign Eagle directory as a writable Qitu library refuses without modifying it', async (t) => {
  const dir = await temporary(t);
  dir.name = 'Example.library';
  await writeFile(join(dir.path, 'metadata.json'), '{"folders":[]}');
  await assert.rejects(open(dir), /Eagle/);
  assert.deepEqual(await readdir(dir.path), ['metadata.json']);
});

test('missing configuration never causes a nested library, even after renaming', async (t) => {
  const parent = await temporary(t);
  const lib = await open(parent);
  const row = incoming(185);
  await lib.ingest([row]);
  const dir = await parent.getDirectoryHandle('Qitu.library');
  const marker = join(dir.path, 'qitu.json');
  const backup = join(parent.path, 'qitu-backup');
  await rename(marker, backup);
  const before = await readdir(dir.path, { recursive: true });
  await assert.rejects(open(dir), /qitu\.json/);
  await assert.rejects(open(parent), /qitu\.json/);
  await assert.rejects(lib.addFolder('误写'), /qitu\.json/);
  dir.name = '改名后';
  await assert.rejects(open(dir), /qitu\.json/);
  assert.deepEqual(await readdir(dir.path, { recursive: true }), before);
  await rename(backup, marker);
  assert.equal((await open(dir)).get(row.id).name, row.asset.name);
});

test('missing index records protect remaining originals or thumbnails until restored', async (t) => {
  const parent = await temporary(t);
  const lib = await open(parent);
  const row = incoming(186);
  await lib.ingest([row]);
  const dir = await parent.getDirectoryHandle('Qitu.library');
  const index = join(dir.path, 'index', 'delta-0000000001.json');
  const backup = join(parent.path, 'delta-backup');
  await rename(index, backup);
  const original = join(dir.path, 'originals');
  await assert.rejects(open(dir), /没有可用索引/);
  await rename(original, join(parent.path, 'originals-backup'));
  const before = await readdir(dir.path, { recursive: true });
  await assert.rejects(open(parent), /恢复 index/);
  assert.deepEqual(await readdir(dir.path, { recursive: true }), before);
  await rename(join(parent.path, 'originals-backup'), original);
  await rename(backup, index);
  assert.equal((await open(parent)).catalog.assets.size, 1);
});

test('an interrupted first import protects committed media and explains recovery', async (t) => {
  const parent = await temporary(t);
  const lib = await open(parent);
  const row = incoming(187);
  parent.options.fail = (path) => path.includes('delta-');
  await assert.rejects(lib.ingest([row]), /首次导入中断.*originals/);
  parent.options.fail = undefined;
  const before = await readdir(parent.path, { recursive: true });
  await assert.rejects(open(parent), /保留原目录/);
  await assert.rejects(lib.addFolder('误写'), /保留原目录/);
  const recovered = await open(await temporary(t));
  const original = await readFile(
    join(parent.path, 'Qitu.library', 'originals', row.id.slice(0, 2), mediaName(row.asset, false)),
  );
  await recovered.ingest([{ ...row, media: { ...row.media, original: new Blob([original]) } }]);
  assert.equal(await (await recovered.read(row.asset)).text(), 'qitu-187');
  assert.deepEqual(await readdir(parent.path, { recursive: true }), before);
});

test('old empty, zero-byte failed and successfully purged libraries stay writable', async (t) => {
  const parent = await temporary(t);
  const dir = await parent.getDirectoryHandle('Qitu.library', { create: true });
  await open(dir);
  assert.deepEqual((await readdir(dir.path)).sort(), ['index', 'qitu.json']);
  const row = incoming(188);
  const area = await dir.getDirectoryHandle('originals', { create: true });
  const shard = await area.getDirectoryHandle(row.id.slice(0, 2), { create: true });
  await writeFile(join(shard.path, mediaName(row.asset, false)), '');
  await writeFile(join(dir.path, 'index', 'delta-0000000001.json'), '');
  const lib = await open(parent);
  assert.equal(lib.hasContents, false);
  await lib.ingest([row]);
  await lib.trash([row.id]);
  await lib.purge([row.id]);
  const empty = await open(dir);
  assert.equal(empty.hasContents, false);
  await empty.ingest([row]);
  assert.equal((await open(parent)).catalog.assets.size, 1);
});

test('Eagle structure without a suffix is protected, ordinary parents remain selectable', async (t) => {
  const parent = await temporary(t);
  const eagle = await parent.getDirectoryHandle('灵感库', { create: true });
  await writeFile(join(eagle.path, 'metadata.json'), '{"folders":[]}');
  const images = await eagle.getDirectoryHandle('images', { create: true });
  await images.getDirectoryHandle('XY.info', { create: true });
  const before = await readdir(eagle.path, { recursive: true });
  await assert.rejects(open(eagle), /Eagle/);
  await writeFile(join(parent.path, 'metadata.json'), '{"project":true}');
  const ordinary = await parent.getDirectoryHandle('images', { create: true });
  await writeFile(join(ordinary.path, 'photo.png'), 'kept');
  await parent.getDirectoryHandle('index', { create: true });
  await open(parent);
  assert.deepEqual(await readdir(eagle.path, { recursive: true }), before);
  assert.equal(await readFile(join(ordinary.path, 'photo.png'), 'utf8'), 'kept');
});
