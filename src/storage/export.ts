// SPDX-License-Identifier: AGPL-3.0-only
import { safeName, type Asset } from '../core/model.ts';
import type { Library } from './library.ts';
import { isMissing } from './store.ts';

export function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.download = name;
  anchor.href = url;
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 30000);
}

export async function exportOriginals(lib: Library, items: Asset[]) {
  if (items.length === 1) {
    const item = items[0];
    download(await lib.read(item), safeName(item.name) + '.' + item.ext);
    return;
  }
  const picker = (
    window as Window & {
      showDirectoryPicker?: (options: { mode: 'readwrite' }) => Promise<FileSystemDirectoryHandle>;
    }
  ).showDirectoryPicker;
  if (!picker) throw new Error('批量导出需要 Chrome 或 Edge 支持文件夹访问');
  const dir = await picker.call(window, { mode: 'readwrite' });
  for (const item of items) {
    const stem = safeName(item.name);
    let filename = stem + '.' + item.ext;
    for (let i = 2; ; i++) {
      try {
        await dir.getFileHandle(filename);
        filename = stem + ' (' + i + ').' + item.ext;
      } catch (err) {
        if (isMissing(err)) break;
        throw err;
      }
    }
    const file = await lib.read(item);
    const handle = await dir.getFileHandle(filename, { create: true });
    const out = await handle.createWritable();
    await file.stream().pipeTo(out);
  }
}
