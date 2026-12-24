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
  assert.deepEqual(first.tags, ['网页']);
  assert.equal(await (await lib.read(first)).text(), 'abc');
  await importFiles(lib, files.slice(0, 3), '', [], signal, () => {}, factory);
  assert.equal(stats.decoded, 3);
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
