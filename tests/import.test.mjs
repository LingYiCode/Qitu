// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { importFiles, fromFiles, fromDrop } from '../src/core/import.ts';
import { fileId } from '../src/core/media.ts';
import { MemoryStore } from '../src/storage/store.ts';
import { Library } from '../src/storage/library.ts';

function processors() {
  const stats = { decoded: 0, disposed: 0 };
  const factory = () => ({
    hash: fileId,
    async image(file) {
      stats.decoded++;
      if (file.name === 'bad.png') throw Error('Corrupt image');
      return {
        width: 480,
        height: 360,
        duration: 0,
        colors: ['#abc123'],
        fingerprint: '1234567890abcdef',
        thumbnail: new Blob(['example']),
      };
    },
    dispose() {
      stats.disposed++;
    },
  });
  return { stats, factory };
}
test('import uses content hashes and only decodes new images once', async () => {
  const lib = new Library(new MemoryStore());
  const { stats, factory } = processors();
  const files = fromFiles([
    new File(['abc'], 'a.png'),
    new File(['abc'], 'copy.png'),
    new File(['xyz'], 'b.jpg'),
    new File(['txt'], 'skip.txt'),
    new File(['broken'], 'bad.png'),
  ]);
  const signal = new AbortController().signal;
  const report = await importFiles(lib, files, '', ['网页'], signal, () => {}, factory);
  assert.equal(report.added, 2);
  assert.equal(report.duplicates, 1);
  assert.equal(report.ignored, 1);
  assert.equal(report.failed, 1);
  assert.equal(stats.decoded, 3);
  assert(stats.disposed > 0);
  assert.equal(lib.catalog.assets.size, 2);
  const first = lib.get(await fileId(files[0].file));
  assert.equal(first.name, 'a');
  assert.deepEqual(first.tags, ['网页']);
  assert.equal(await (await lib.read(first)).text(), 'abc');
  await importFiles(lib, files.slice(0, 3), '', [], signal, () => {}, factory);
  assert.equal(stats.decoded, 3);
});
test('duplicate imports keep the first selected filename even when a later hash finishes first', async () => {
  const lib = new Library(new MemoryStore());
  const files = fromFiles([new File(['xyz'], '第一份.jpg'), new File(['xyz'], '第二份.jpeg')]);
  files[0].path = ['首选'];
  files[1].path = ['备选'];
  const { factory, stats } = processors();
  const delayed = () => ({
    ...factory(),
    async hash(file) {
      if (file === files[0].file) await new Promise((resolve) => setTimeout(resolve, 20));
      return fileId(file);
    },
  });
  await importFiles(lib, files, '', [], new AbortController().signal, () => {}, delayed);
  const item = lib.get(await fileId(files[0].file));
  assert.equal(item.name, '第一份');
  assert.equal(item.ext, 'jpg');
  assert.equal(item.folders.length, 2);
  assert.equal((await lib.read(item)).name, '第一份.jpg');
  assert.equal(stats.decoded, 1);
});
test('import can be cancelled between batches without losing committed files', async () => {
  const lib = new Library(new MemoryStore());
  const controller = new AbortController();
  const files = fromFiles(Array.from({ length: 100 }, (_, i) => new File([String(i)], i + '.jpg')));
  const { factory } = processors();
  const report = await importFiles(
    lib,
    files,
    '',
    [],
    controller.signal,
    (p) => {
      if (p.added) controller.abort();
    },
    factory,
  );
  assert.equal(report.added, 8);
  assert.equal(lib.catalog.assets.size, 8);
});

function largeImages() {
  const pixels = new Blob([new Uint8Array(2 * 1024 * 1024)]);
  return fromFiles(Array.from({ length: 10 }, (_, i) => new File([pixels, String(i)], i + '.jpg')));
}

test('large imports commit one full worker wave and can stop before the next batch', async () => {
  const lib = new Library(new MemoryStore());
  const { factory, stats } = processors();
  const controller = new AbortController();
  const files = largeImages();
  const report = await importFiles(
    lib,
    files,
    '',
    [],
    controller.signal,
    (p) => {
      if (p.added) controller.abort();
    },
    factory,
  );
  assert(stats.disposed > 0 && stats.disposed <= 4);
  assert.equal(report.added, stats.disposed);
  assert.equal(report.done, stats.disposed);
  assert.equal(stats.decoded, stats.disposed);
  assert.equal(lib.get(await fileId(files[0].file)).name, '0');
});

test('a large copy across batches retains its first name and both destinations', async () => {
  const lib = new Library(new MemoryStore());
  const { factory, stats } = processors();
  const files = largeImages();
  files[0].path = ['首选'];
  files[8] = { file: new File([files[0].file], '另一份.jpeg'), path: ['备选'] };
  files[9].file = new File([files[9].file], 'bad.png');
  const report = await importFiles(
    lib,
    files,
    '',
    [],
    new AbortController().signal,
    () => {},
    factory,
  );
  assert.equal(report.done, 10);
  assert.equal(report.added, 8);
  assert.equal(report.duplicates, 1);
  assert.equal(report.failed, 1);
  assert.equal(stats.decoded, 9);
  const first = lib.get(await fileId(files[0].file));
  assert.equal(first.name, '0');
  assert.equal(first.ext, 'jpg');
  assert.equal(first.folders.length, 2);
});

test('mixed files and a first wave without new thumbnails give feedback by the eighth input', async () => {
  for (const first of ['broken', 'mixed', 'existing', 'ignored']) {
    const lib = new Library(new MemoryStore());
    const files = largeImages();
    const { factory } = processors();
    const controller = new AbortController();
    if (first === 'mixed') files[0].file = new File(['tiny'], 'tiny.png');
    for (const input of files.slice(0, 4)) {
      if (first === 'broken') input.file = new File([input.file], 'bad.png');
      if (first === 'ignored') input.file = new File([input.file], '.hidden.jpg');
    }
    if (first === 'existing')
      await importFiles(lib, files.slice(0, 4), '', [], controller.signal, () => {}, factory);
    const result = await importFiles(
      lib,
      files,
      '',
      [],
      controller.signal,
      (p) => {
        if (p.added) controller.abort();
      },
      factory,
    );
    assert.equal(result.done, 8);
    assert.equal(result.added, first === 'mixed' ? 8 : 4);
    assert.equal(result.failed, first === 'broken' ? 4 : 0);
    assert.equal(result.duplicates, first === 'existing' ? 4 : 0);
    assert.equal(result.ignored, first === 'ignored' ? 4 : 0);
  }
});

test('drop reads all batches of a directory and skips library internals', async () => {
  const file = (i) => ({ isFile: true, file: (resolve) => resolve(new File(['abc'], i + '.png')) });
  const dir = (name, sets) => ({
    isDirectory: true,
    name,
    createReader: () => ({ readEntries: (resolve) => resolve(sets.shift() ?? []) }),
  });
  const entries = [dir('参考', [[file(1)], [file(2)]]), dir('Qitu.library', [[file(3)]])];
  const inputs = await fromDrop({ items: entries.map((e) => ({ webkitGetAsEntry: () => e })) });
  assert.deepEqual(
    inputs.map((i) => i.file.name),
    ['1.png', '2.png'],
  );
  assert.deepEqual(inputs[0].path, ['参考']);
});

test('nested folder scans preserve file order, cap pending reads and stop before import', async () => {
  let active = 0,
    peak = 0,
    opened = 0;
  function source() {
    const file = (n) => ({
      isFile: true,
      file(resolve) {
        opened++;
        peak = Math.max(peak, ++active);
        const finish = () => {
          active--;
          resolve(new File(['photo'], n + '.png'));
        };
        if (n % 4) setImmediate(finish);
        else setTimeout(finish, 3);
      },
    });
    const dir = (name, children) => ({
      name,
      isDirectory: true,
      createReader() {
        const chunks = [children.slice(0, 10), children.slice(10)];
        return {
          readEntries(resolve) {
            resolve(chunks.shift() || []);
          },
        };
      },
    });
    const folders = Array.from({ length: 12 }, (_, i) =>
      dir(
        '子目录' + i,
        Array.from({ length: 30 }, (_, j) => file(i * 30 + j)),
      ),
    );
    return { items: [{ webkitGetAsEntry: () => dir('根目录', folders) }] };
  }
  const files = await fromDrop(source());
  assert.equal(files.length, 360);
  assert.equal(peak, 24);
  assert.deepEqual(files[143].path, ['根目录', '子目录4']);
  assert(files.every((entry, index) => entry.file.name === index + '.png'));
  const control = new AbortController();
  opened = 0;
  const cancelled = await fromDrop(source(), control.signal, (n) => {
    assert.equal(n, 64);
    control.abort();
  });
  assert.deepEqual(cancelled, []);
  assert(opened >= 64 && opened < 88);
  assert.equal(active, 0);
});

test('Eagle migration reads source files only, maps every folder and skips deleted items and thumbnails', async () => {
  const { readEagle, looksLikeEagle } = await import('../src/core/eagle.ts');
  const { folderPath } = await import('../src/core/model.ts');
  const root = '灵感.library';
  const sub = (id, name, contents) => ({
    path: [root, 'images', id + '.info'],
    file: new File([contents], name),
  });
  const meta = (id, info) => sub(id, 'metadata.json', JSON.stringify(info));
  const source = [
    {
      path: [root],
      file: new File(
        [
          JSON.stringify({
            folders: [
              { id: 'parent', name: '设计', children: [{ id: 'a', name: '海报' }] },
              { id: 'b', name: '插画' },
            ],
          }),
        ],
        'metadata.json',
      ),
    },
    meta('IL1', {
      name: '月色',
      ext: 'jpg',
      url: 'https://example.org/1',
      tags: ['月亮', '海边'],
      star: 4,
      folders: ['a', 'b'],
      annotation: '旧库笔记',
    }),
    sub('IL1', 'thumbnail_01.jpg', 'oversized duplicate'),
    sub('IL1', '月色_thumbnail.jpg', 'oversized duplicate'),
    sub('IL1', 'renamed.JPG', 'image'),
    meta('IL2', { name: '删除', ext: 'png', isDeleted: true }),
    sub('IL2', '删除.png', 'discard'),
    meta('IL3', { name: '书签', ext: 'url' }),
    sub('IL3', '书签_thumbnail.png', 'bookmark'),
    sub('IL4', 'metadata.json', 'not JSON'),
  ];
  assert(looksLikeEagle(source));
  const controller = new AbortController();
  const plan = await readEagle(source, controller.signal, () => {});
  assert.equal(plan.files.length, 1);
  assert.equal(plan.ignored, 2);
  assert.equal(plan.failed, 1);
  assert.equal(await plan.files[0].file.text(), 'image');
  const lib = new Library(new MemoryStore());
  const { factory } = processors();
  await importFiles(lib, plan.files, '', [], controller.signal, () => {}, factory);
  const a = [...lib.catalog.assets.values()][0];
  assert.equal(a.name, '月色');
  assert.equal(a.rating, 4);
  assert.equal(a.source, 'https://example.org/1');
  assert.equal(a.note, '旧库笔记');
  assert.deepEqual(a.tags, ['月亮', '海边']);
  assert.deepEqual(
    a.folders.map((id) => folderPath(lib.catalog.folders, id)),
    ['灵感 (Eagle) / 设计 / 海报', '灵感 (Eagle) / 插画'],
  );
  await lib.edit([a.id], '修改备注', () => ({ note: '当前备注' }));
  const result = await importFiles(lib, plan.files, '', [], controller.signal, () => {}, factory);
  assert.equal(result.duplicates, 1);
  assert.equal(lib.get(a.id).note, '当前备注');
  assert.equal(lib.catalog.folders.length, 4);
  assert.equal(await source[4].file.text(), 'image');
  await assert.rejects(
    readEagle(source.slice(1), controller.signal, () => {}),
    /根目录/,
  );
});
