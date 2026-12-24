// SPDX-License-Identifier: AGPL-3.0-only
import { samples } from './art.ts';
import { importFiles } from './core/import.ts';
import { emptyFilters } from './core/model.ts';
import { MemoryStore } from './storage/store.ts';
import { Library } from './storage/library.ts';

export async function demoLibrary() {
  const lib = new Library(new MemoryStore(true));
  const controller = new AbortController();
  const files = samples.map(([name, folder, , draw]) => ({
    file: new File([draw()], name + '.svg', { type: 'image/svg+xml' }),
    path: [folder],
  }));
  const stats = await importFiles(lib, files, '', [], controller.signal, () => {});
  if (stats.failed) throw new Error(stats.errors[0]);
  const ids = [...lib.catalog.assets.keys()];
  const date = Date.now();
  await lib.edit(ids, '示例信息', (item, i) => {
    const example = samples.find((s) => s[0] === item.name)!;
    return {
      created: date - i * 5400_000,
      favorite: i % 4 === 1,
      rating: [5, 4, 0, 3][i % 4],
      tags: [example[2], example[1]],
      note: i === 0 ? '暮色中的远山与河流，适合作为配色参考。' : '',
    };
  });
  await lib.saveSmart('高分灵感', { ...emptyFilters, rating: 4 });
  return new Library(lib.store);
}
