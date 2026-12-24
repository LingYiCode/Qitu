// SPDX-License-Identifier: AGPL-3.0-only
import { safeName, type Asset } from '../core/model.ts';
import type { Library } from './library.ts';
import { isMissing, writeFile } from './store.ts';

export function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.download = name;
  anchor.href = url;
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 30000);
}

export async function exportOriginals(
  lib: Library,
  items: Asset[],
  signal?: AbortSignal,
  onProgress?: (done: number) => void,
) {
  if (items.length === 1) {
    const item = items[0];
    download(await lib.read(item), safeName(item.name) + '.' + item.ext);
    return 1;
  }
  const picker = (
    window as Window & {
      showDirectoryPicker?: (options: { mode: 'readwrite' }) => Promise<FileSystemDirectoryHandle>;
    }
  ).showDirectoryPicker;
  if (!picker) throw new Error('批量导出需要 Chrome 或 Edge 支持文件夹访问');
  const dir = await picker.call(window, { mode: 'readwrite' });
  return exportTo(lib, items, dir, signal, onProgress);
}

export async function exportTo(
  lib: Library,
  items: Asset[],
  dir: FileSystemDirectoryHandle,
  signal?: AbortSignal,
  onProgress?: (done: number) => void,
) {
  const suffixes = new Map<string, number>();
  let done = 0;
  for (const item of items) {
    if (signal?.aborted) break;
    const stem = safeName(item.name);
    const key = stem.toLowerCase() + '.' + item.ext;
    let filename: string;
    for (let i = suffixes.get(key) ?? 1; ; i++) {
      if (signal?.aborted) return done;
      filename = stem + (i > 1 ? ' (' + i + ')' : '') + '.' + item.ext;
      try {
        await dir.getFileHandle(filename);
      } catch (err) {
        if (isMissing(err)) {
          suffixes.set(key, i + 1);
          break;
        }
        if (err instanceof Error && err.name === 'TypeMismatchError') continue;
        throw err;
      }
    }
    const file = await lib.read(item);
    if (signal?.aborted) break;
    await writeFile(dir, filename, file);
    done++;
    onProgress?.(done);
  }
  return done;
}
