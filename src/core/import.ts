// SPDX-License-Identifier: AGPL-3.0-only
import {
  baseName,
  extensionOf,
  extensions,
  isVideo,
  type Asset,
  type ImportTarget,
} from './model.ts';
import { analyzeFrame, fileId, type Analysis } from './media.ts';
import type { Incoming, Library, ImportStats } from '../storage/library.ts';
import { eachLimit, type Media } from '../storage/store.ts';

export type InputFile = ImportTarget & { file: File };
export type Progress = ImportStats & {
  done: number;
  total: number;
  failed: number;
  ignored: number;
  errors: string[];
};
export function fromFiles(files: Iterable<File>): InputFile[] {
  return Array.from(files, (file) => ({
    file,
    path: file.webkitRelativePath?.split('/').slice(0, -1) ?? [],
  }));
}

function skipFolder(name: string) {
  return name.toLowerCase() === 'qitu.library' || name.startsWith('.');
}
type ScanEntry = { entry: FileSystemEntry; path: string[] };
export async function fromDrop(
  data: DataTransfer,
  signal?: AbortSignal,
  onScan?: (count: number) => void,
) {
  if (signal?.aborted) return [];
  const entries = Array.from(data.items)
    .map((i) => i.webkitGetAsEntry?.())
    .filter((e): e is FileSystemEntry => !!e);
  if (!entries.some((e) => e.isDirectory)) return fromFiles(data.files);
  const output: InputFile[] = [];
  // One global limit for each level prevents nested directories multiplying file reads.
  // Merge by position, never completion order, for deterministic duplicate handling.
  let level: ScanEntry[] = entries.map((entry) => ({ entry, path: [] }));
  let count = 0;
  while (level.length) {
    const files: InputFile[] = [];
    const children: ScanEntry[][] = [];
    await eachLimit(level, 24, async ({ entry, path }, index) => {
      if (signal?.aborted) return;
      if (entry.isFile) {
        const file = await new Promise<File>((resolve, reject) =>
          (entry as FileSystemFileEntry).file(resolve, reject),
        );
        files[index] = { file, path };
        if (++count % 64 === 0 && !signal?.aborted) onScan?.(count);
      } else if (entry.isDirectory && !skipFolder(entry.name)) {
        const reader = (entry as FileSystemDirectoryEntry).createReader();
        const nextPath = [...path, entry.name];
        const next: ScanEntry[] = [];
        children[index] = next;
        while (!signal?.aborted) {
          const group = await new Promise<FileSystemEntry[]>((resolve, reject) =>
            reader.readEntries(resolve, reject),
          );
          if (!group.length) break;
          for (const child of group) next.push({ entry: child, path: nextPath });
        }
      }
    });
    if (signal?.aborted) return [];
    for (const input of files) if (input) output.push(input);
    level = children.flat();
  }
  return output;
}

async function nativeFrame(file: File, video: boolean) {
  const url = URL.createObjectURL(file);
  const source = video ? document.createElement('video') : new Image();
  try {
    await new Promise<void>((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error('读取超时')), 20000);
      const finish = () => {
        clearTimeout(timeout);
        resolve();
      };
      source.onerror = () => {
        clearTimeout(timeout);
        reject(new Error('格式不支持或文件损坏'));
      };
      if (source instanceof HTMLVideoElement) {
        source.muted = true;
        source.preload = 'auto';
        source.onloadeddata = () => {
          if (source.duration > 0.25) {
            source.onseeked = finish;
            source.currentTime = Math.min(0.8, source.duration * 0.1);
          } else finish();
        };
      } else source.onload = finish;
      source.src = url;
    });
    if (source instanceof HTMLVideoElement) {
      return await analyzeFrame(
        source,
        source.videoWidth,
        source.videoHeight,
        Number.isFinite(source.duration) ? source.duration : 0,
      );
    }
    return await analyzeFrame(source, source.naturalWidth, source.naturalHeight);
  } finally {
    source.removeAttribute('src');
    if (source instanceof HTMLVideoElement) source.load();
    URL.revokeObjectURL(url);
  }
}

// A lane owns one worker and has at most one in-flight message.
class Processor {
  worker?: Worker;
  constructor() {
    if (typeof Worker === 'undefined') return;
    const url = URL.createObjectURL(new Blob([__WORKER_SOURCE__], { type: 'text/javascript' }));
    try {
      this.worker = new Worker(url);
    } catch {
      /* A browser may block workers on file: pages. */
    } finally {
      URL.revokeObjectURL(url);
    }
  }
  dispose() {
    this.worker?.terminate();
    this.worker = undefined;
  }
  send<T>(action: string, file: File) {
    return new Promise<T>((resolve, reject) => {
      const worker = this.worker!;
      const timer = setTimeout(() => {
        this.dispose();
        reject(new Error('解码超时'));
      }, 30000);
      worker.onmessage = ({ data }) => {
        clearTimeout(timer);
        if (data.error) reject(new Error(data.error));
        else resolve(data.result);
      };
      worker.onerror = (event) => {
        event.preventDefault();
        clearTimeout(timer);
        this.dispose();
        reject(new Error('后台处理失败'));
      };
      worker.postMessage({ action, file });
    });
  }
  async hash(file: File) {
    if (this.worker)
      try {
        return await this.send<string>('hash', file);
      } catch {
        /* Retry natively. */
      }
    return fileId(file);
  }
  async image(file: File) {
    const ext = extensionOf(file.name);
    if (isVideo(ext)) return nativeFrame(file, true);
    if (this.worker && ext !== 'svg')
      try {
        return await this.send<Analysis>('image', file);
      } catch {
        /* DOM decoders also support SVG and some icon formats. */
      }
    return nativeFrame(file, false);
  }
}

function prepare(
  file: File,
  id: string,
  analysis: Analysis,
  now: number,
): { asset: Asset; media: Media } {
  const { thumbnail, ...metadata } = analysis;
  return {
    asset: {
      id,
      name: baseName(file.name),
      ext: extensionOf(file.name),
      size: file.size,
      created: now,
      modified: now,
      tags: [],
      folders: [],
      source: '',
      note: '',
      removed: 0,
      rating: 0,
      favorite: false,
      ...metadata,
    },
    media: { original: file, thumbnail },
  };
}

export async function importFiles(
  lib: Library,
  inputs: InputFile[],
  folder: string,
  tags: string[],
  signal: AbortSignal,
  notify: (p: Progress) => void,
  factory = () => new Processor(),
) {
  const progress: Progress = {
    done: 0,
    total: inputs.length,
    added: 0,
    restored: 0,
    duplicates: 0,
    failed: 0,
    ignored: 0,
    errors: [],
  };
  const update = () => notify({ ...progress, errors: [...progress.errors] });
  const concurrency = Math.min(
    4,
    Math.max(1, Math.floor((globalThis.navigator?.hardwareConcurrency || 4) / 2)),
  );
  const lanes = Array.from({ length: Math.min(concurrency, inputs.length) }, factory);
  // For large images, commit one file per worker before completing the
  // usual first eight. All workers stay busy and later batch boundaries stay
  // intact. A small or mixed first batch still needs only one transaction.
  const largeStart =
    inputs.length > lanes.length &&
    inputs.slice(0, 8).every(({ file }) => file.size >= 2 * 1024 * 1024);
  update();
  try {
    for (let start = 0; start < inputs.length && !signal.aborted; ) {
      let maxCount = start === 0 ? 8 : 48;
      if (largeStart && start < 8) maxCount = start === 0 ? lanes.length : 8 - start;
      let end = start,
        bytes = 0;
      while (
        end < inputs.length &&
        end - start < maxCount &&
        (end === start || bytes + inputs[end].file.size <= 96 * 1024 * 1024)
      ) {
        bytes += inputs[end++].file.size;
      }
      // Share decoded pixels only. Worker completion order must not decide which
      // of several identical files supplies the displayed name and extension.
      const prepared = new Map<string, Promise<Analysis>>();
      const created = Date.now();
      const output: (Incoming | undefined)[] = [];
      let next = start;
      await Promise.all(
        lanes.map(async (lane) => {
          while (next < end && !signal.aborted) {
            const i = next++,
              { file, ...target } = inputs[i];
            try {
              if (
                !extensions.includes(extensionOf(file.name)) ||
                (!target.fields && target.path.some(skipFolder)) ||
                file.name.startsWith('.')
              ) {
                progress.ignored++;
                continue;
              }
              if (file.size > 256 * 1024 * 1024) throw new Error('单文件超过 256 MB');
              if (!file.size) throw new Error('文件为空');
              const id = await lane.hash(file);
              if (lib.get(id)) {
                output[i - start] = { id, ...target };
                continue;
              }
              if (!prepared.has(id)) prepared.set(id, lane.image(file));
              const metadata = await prepared.get(id)!;
              output[i - start] = { id, ...target, ...prepare(file, id, metadata, created) };
            } catch (err) {
              progress.failed++;
              if (progress.errors.length < 5)
                progress.errors.push(
                  file.name + ' · ' + (err instanceof Error ? err.message : '读取失败'),
                );
            } finally {
              progress.done++;
              if (progress.done % 8 === 0) update();
            }
          }
        }),
      );
      const items = output.filter((item): item is Incoming => !!item);
      if (items.length) {
        const stats = await lib.ingest(items, folder, tags);
        progress.added += stats.added;
        progress.duplicates += stats.duplicates;
        progress.restored += stats.restored;
      }
      update();
      start = end;
    }
  } finally {
    for (const lane of lanes) lane.dispose();
  }
  return progress;
}
