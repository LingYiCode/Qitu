// SPDX-License-Identifier: AGPL-3.0-only
import { IndexedStore } from './indexed.ts';
import { yieldToBrowser } from './schedule.ts';
import {
  applyChange,
  extensions,
  newCatalog,
  newId,
  validId,
  validateChange,
  type Asset,
  type Catalog,
  type Change,
} from '../core/model.ts';

export type Media = { original: Blob; thumbnail: Blob };
export type StorageKind = 'disk' | 'browser' | 'demo' | 'memory';
export interface Store {
  kind: StorageKind;
  name: string;
  initial: Catalog;
  close?(): void;
  get(asset: Asset, thumbnail: boolean): Promise<Blob>;
  persist(change: Change, media: Map<string, Media>, catalog: Catalog): Promise<number>;
}

export class MemoryStore implements Store {
  name: string;
  kind: 'demo' | 'memory';
  initial = newCatalog();
  files = new Map<string, Media>();
  constructor(demo = false) {
    this.kind = demo ? 'demo' : 'memory';
    this.name = demo ? '示例素材库' : '临时素材库';
  }
  async get(asset: Asset, thumbnail: boolean) {
    const files = this.files.get(asset.id);
    if (!files) throw new Error('文件不存在');
    return thumbnail ? files.thumbnail : files.original;
  }
  async persist(change: Change, media: Map<string, Media>) {
    for (const [id, files] of media) this.files.set(id, files);
    for (const id of change.remove ?? []) this.files.delete(id);
    return 0;
  }
}

type Directory = FileSystemDirectoryHandle;
type Header = { version: 1; id: string; name: string };
type RecordInfo = { rev: number; name: string; full: boolean };
type RecordFile = { rev: number; change: Change };
const marker = 'qitu.json';
const folderName = 'Qitu.library';
const recordName = /^(full|delta)-(\d{10})\.json$/;
const consolidateEvery = 64;
export const isMissing = (err: unknown) => err instanceof Error && err.name === 'NotFoundError';
const conflict = () => new Error('素材库已在其他窗口更新，请重新打开该库');
const missingHeader = () => new Error('素材库缺少 qitu.json，请从备份恢复配置。');
async function optionalFile(dir: Directory, name: string) {
  try {
    return await (await dir.getFileHandle(name)).getFile();
  } catch (err) {
    if (isMissing(err)) return null;
    throw err;
  }
}
async function optionalDirectory(dir: Directory, name: string) {
  try {
    return await dir.getDirectoryHandle(name);
  } catch (err) {
    if (isMissing(err) || (err instanceof Error && err.name === 'TypeMismatchError')) return;
    throw err;
  }
}
async function eagleLibrary(dir: Directory) {
  if (!(await optionalFile(dir, 'metadata.json'))) return false;
  if (dir.name.toLowerCase().endsWith('.library')) return true;
  const images = await optionalDirectory(dir, 'images');
  if (images) {
    for await (const name of images.keys()) if (/\.info$/i.test(name)) return true;
  }
  return false;
}
// An aborted first import can leave zero-byte placeholders. Never mistake
// nonempty media for a clean, writable library when every index is missing.
async function hasMedia(dir: Directory) {
  for (const area of ['originals', 'thumbnails']) {
    const root = await optionalDirectory(dir, area);
    if (!root) continue;
    for await (const part of root.keys()) {
      if (!/^[\da-f]{2}$/i.test(part)) {
        if (
          extensions.includes(part.split('.').at(-1)!.toLowerCase()) &&
          (await optionalFile(root, part))?.size
        )
          return true;
        continue;
      }
      const shard = await optionalDirectory(root, part);
      if (!shard) continue;
      for await (const name of shard.keys()) {
        if ((await optionalFile(shard, name))?.size) return true;
      }
    }
  }
  return false;
}
async function requireEmptyMedia(dir: Directory) {
  if (await hasMedia(dir))
    throw new Error(
      '素材库仍有文件，但没有可用索引。请保留原目录并从备份恢复 index。若首次导入中断，请在其他位置新建库，重新导入 originals 中的原件。',
    );
}
async function checkParent(dir: Directory) {
  if (await eagleLibrary(dir))
    throw new Error('这是其他应用的资源库。请使用「导入 → 从 Eagle 资源库迁入」。');
  const index = await optionalDirectory(dir, 'index');
  if (index) {
    for await (const name of index.keys()) if (recordName.test(name)) throw missingHeader();
    if (await hasMedia(dir)) throw missingHeader();
  }
}
async function isEmpty(dir: Directory) {
  for await (const _entry of dir.keys()) return false;
  return true;
}
export async function writeFile(
  dir: Directory,
  name: string,
  data: string | Blob | Iterable<string>,
) {
  const handle = await dir.getFileHandle(name, { create: true });
  const output = await handle.createWritable();
  const parts = typeof data === 'string' || data instanceof Blob ? [data] : data;
  let writing: Promise<void> | undefined;
  try {
    // Prepare the next part during the preceding write. Only close() publishes
    // the replacement, and at most two chunks are live at the same time.
    for (const part of parts) {
      if (writing) await writing;
      writing = output.write(part);
    }
    await writing;
    await output.close();
  } catch (err) {
    await writing?.catch(() => {});
    await output.abort().catch(() => {});
    throw err;
  }
}
async function locked<T>(key: string, fn: () => Promise<T>): Promise<T> {
  if (globalThis.navigator?.locks) return await navigator.locks.request('qitu-' + key, fn);
  return fn();
}
async function readHeader(dir: Directory) {
  const file = await optionalFile(dir, marker);
  if (!file) return null;
  const header = JSON.parse(await file.text()) as Header;
  if (
    header?.version !== 1 ||
    typeof header.id !== 'string' ||
    !header.id ||
    typeof header.name !== 'string'
  ) {
    throw new Error('不支持的栖图素材库版本');
  }
  return header;
}
async function listRecords(dir: Directory) {
  const records: RecordInfo[] = [];
  for await (const name of dir.keys()) {
    const match = recordName.exec(name);
    if (match) records.push({ rev: Number(match[2]), name, full: match[1] === 'full' });
  }
  records.sort((a, b) => a.rev - b.rev);
  // An interrupted purge and a later ordinary edit can leave both file types at
  // the same revision. Only an empty, unpublished file may be disregarded.
  const newest = records.at(-1)?.rev;
  const published: RecordInfo[] = [];
  for (let i = 0; i < records.length; i++) {
    const row = records[i];
    if (row.rev === newest || records[i - 1]?.rev === row.rev || records[i + 1]?.rev === row.rev) {
      const file = await optionalFile(dir, row.name);
      if (!file) throw conflict();
      if (!file.size) continue;
    }
    if (published.at(-1)?.rev === row.rev) throw new Error('素材库有重复的索引序号，请检查备份');
    published.push(row);
  }
  return published;
}

const recordBatch = 2048;
const pageBytes = 768 * 1024;
const recordStart = (rev: number) => '{"rev":' + rev + ',"change":{"put":[';
// Preserve v1 JSON exactly while avoiding a single multi-megabyte UTF-8
// conversion inside FileSystemWritableFileStream.write().
function* encodeRecord(rev: number, change: Change) {
  if (!change.put || change.put.length < recordBatch * 2) {
    yield JSON.stringify({ rev, change });
    return;
  }
  const { put, ...rest } = change;
  const tail = JSON.stringify(rest);
  const suffix = tail === '{}' ? ']}}' : '],' + tail.slice(1) + '}';
  for (let i = 0; i < put.length; i += recordBatch) {
    const text = JSON.stringify(put.slice(i, i + recordBatch));
    const start = i ? ',' : recordStart(rev);
    yield start + text.slice(1, -1) + (i + recordBatch >= put.length ? suffix : '');
  }
}

// UTF-8 continuation bytes cannot match an ASCII separator. A separator may
// still occur inside a note or nested mark, so only accept prefixes that
// JSON.parse can decode as complete arrays. Other v1 layouts use whole JSON.
async function decodeRecord(file: File, rev: number): Promise<RecordFile> {
  const prefix = recordStart(rev);
  if ((await file.slice(0, prefix.length).text()) !== prefix) return JSON.parse(await file.text());
  const bytes = new Uint8Array(await file.arrayBuffer());
  const text = new TextDecoder();
  const [close, comma, open] = new TextEncoder().encode('},{');
  const put: Asset[] = [];
  function whole() {
    put.length = 0;
    return JSON.parse(text.decode(bytes));
  }
  let from = prefix.length,
    start = performance.now();
  while (bytes.length - from > pageBytes) {
    let end = bytes.indexOf(close, from + pageBytes);
    while (end >= 0 && (bytes[end + 1] !== comma || bytes[end + 2] !== open))
      end = bytes.indexOf(close, end + 1);
    if (end < 0) break;
    let rows: Asset[];
    try {
      rows = JSON.parse('[' + text.decode(bytes.subarray(from, end + 1)) + ']');
    } catch {
      return whole();
    }
    for (const row of rows) put.push(row);
    from = end + 2;
    if (performance.now() - start >= 8) {
      await yieldToBrowser();
      start = performance.now();
    }
  }
  if (!put.length) return whole();
  // Duplicate object keys use the last value. Only prepend rows if our
  // original put array survived parsing of the remaining change object.
  const marker = newId();
  const value = JSON.parse(
    prefix + JSON.stringify(marker) + ',' + text.decode(bytes.subarray(from)),
  );
  if (value?.change?.put?.[0] !== marker) return whole();
  value.change.put = put.concat(value.change.put.slice(1));
  // Release the input before replaying the next index or building search rows.
  (bytes.buffer as ArrayBuffer & { transfer?: (size: number) => ArrayBuffer }).transfer?.(0);
  return value;
}

async function replay(catalog: Catalog, change: Change) {
  if (!Array.isArray(change.put) || change.put.length < recordBatch * 2) {
    validateChange(change);
    applyChange(catalog, change);
    return;
  }
  const { put, ...rest } = change;
  validateChange(rest);
  let start = performance.now();
  for (let i = 0; i < put.length; i += recordBatch) {
    const batch = { put: put.slice(i, i + recordBatch) };
    validateChange(batch);
    applyChange(catalog, batch);
    if (performance.now() - start >= 6) {
      await yieldToBrowser();
      start = performance.now();
    }
  }
  applyChange(catalog, rest);
}

async function loadCatalog(dir: Directory) {
  const records = await listRecords(dir);
  const start = Math.max(
    0,
    records.findLastIndex((record) => record.full),
  );
  const current = records.slice(start);
  const catalog = newCatalog();
  let revision = 0;
  for (let i = 0; i < current.length; i += 8) {
    const batch = await Promise.all(
      current.slice(i, i + 8).map(async (r) => {
        const file = await optionalFile(dir, r.name);
        if (!file) throw conflict();
        // Read small edits in parallel, but expand only one large file at a time.
        return { record: r, source: file.size >= 2 * pageBytes ? file : await file.text() };
      }),
    );
    for (const { record, source } of batch) {
      const value: RecordFile =
        typeof source === 'string' ? JSON.parse(source) : await decodeRecord(source, record.rev);
      if (value?.rev !== record.rev) throw new Error('素材库索引序号不一致');
      const change = value.change;
      if (!change) throw new Error('素材库索引格式错误，请检查备份');
      if (record.full && (!change.put || !change.folders || !change.smart))
        throw new Error('素材库快照不完整');
      if (!record.full && record.rev !== revision + 1)
        throw new Error('素材库缺少索引文件，请从备份恢复');
      await replay(catalog, change);
      revision = record.rev;
    }
  }
  return { catalog, revision, published: records.length > 0 };
}

// Limit concurrent file handles even for a large drag-and-drop batch.
export async function eachLimit<T>(
  items: T[],
  limit: number,
  work: (item: T, index: number) => Promise<void>,
) {
  let next = 0;
  const results = await Promise.allSettled(
    Array.from({ length: Math.min(limit, items.length) }, async () => {
      while (next < items.length) {
        const index = next++;
        await work(items[index], index);
      }
    }),
  );
  for (const result of results) if (result.status === 'rejected') throw result.reason;
}

export function mediaName(asset: Asset, thumb: boolean) {
  if (!validId(asset.id) || !extensions.includes(asset.ext)) throw new Error('无效文件名');
  return asset.id + (thumb ? '.webp' : '.' + asset.ext);
}

export class FolderStore implements Store {
  kind: 'browser' | 'disk';
  name: string;
  initial: Catalog;
  private id: string;
  private revision: number;
  private dir: Directory;
  private index: Directory;
  private shards = new Map<string, Promise<Directory>>();

  private constructor(
    root: Directory,
    index: Directory,
    kind: 'browser' | 'disk',
    header: Header,
    catalog: Catalog,
    revision: number,
  ) {
    this.dir = root;
    this.index = index;
    this.id = header.id;
    this.name = header.name;
    this.kind = kind;
    this.initial = catalog;
    this.revision = revision;
  }

  get handle() {
    return this.dir;
  }

  static async reopen(root: Directory) {
    if (!(await readHeader(root))) throw new Error('找不到上次的素材库，请重新选择文件夹');
    return FolderStore.open(root);
  }

  static async open(parent: Directory, kind: 'browser' | 'disk' = 'disk', existing = false) {
    return locked('open', async () => {
      const direct = await readHeader(parent);
      if (!direct) await checkParent(parent);
      const selected = !!direct || parent.name.toLowerCase() === folderName.toLowerCase();
      let dir = selected ? parent : await optionalDirectory(parent, folderName);
      if (!dir) {
        if (existing) throw new Error('找不到上次的浏览器素材库，请检查备份。');
        dir = await parent.getDirectoryHandle(folderName, { create: true });
      }
      let header = direct ?? (await readHeader(dir));
      if (!header) {
        if (existing) throw new Error('浏览器素材库缺少配置文件，请检查备份');
        if (dir !== parent) await checkParent(dir);
        if (!(await isEmpty(dir)))
          throw new Error('Qitu.library 已有其他内容且缺少 qitu.json，请检查备份或选择其他文件夹');
        header = {
          version: 1,
          id: newId(),
          name: kind === 'browser' ? '浏览器素材库' : parent.name || '本地素材库',
        };
        await writeFile(dir, marker, JSON.stringify(header));
        await dir.getDirectoryHandle('index', { create: true });
      }
      const index = await optionalDirectory(dir, 'index');
      if (!index) throw new Error('素材库缺少 index 文件夹，请从备份恢复索引。');
      return locked(header.id, async () => {
        const { catalog, revision, published } = await loadCatalog(index);
        if (!published) await requireEmptyMedia(dir);
        return new FolderStore(dir, index, kind, header, catalog, revision);
      });
    });
  }
  private async location(asset: Asset, thumb: boolean, create: boolean) {
    const file = mediaName(asset, thumb);
    const area = thumb ? 'thumbnails' : 'originals';
    const shard = asset.id.slice(0, 2);
    const key = area + '/' + shard;
    if (!this.shards.has(area))
      this.shards.set(area, this.dir.getDirectoryHandle(area, { create }));
    if (!this.shards.has(key)) {
      this.shards.set(
        key,
        this.shards.get(area)!.then((dir) => dir.getDirectoryHandle(shard, { create })),
      );
    }
    try {
      const dir = await this.shards.get(key)!;
      return { dir, file };
    } catch (err) {
      this.shards.delete(key);
      this.shards.delete(area);
      throw err;
    }
  }
  async get(asset: Asset, thumb: boolean) {
    const { dir, file } = await this.location(asset, thumb, false);
    return (await dir.getFileHandle(file)).getFile();
  }
  private async saveMedia(asset: Asset, media: Media) {
    // Wait for both writes even when one fails, so retries cannot race an old write.
    await eachLimit([false, true], 2, async (thumb) => {
      const { dir, file } = await this.location(asset, thumb, true);
      const data = thumb ? media.thumbnail : media.original;
      await writeFile(dir, file, data);
    });
  }
  private async deleteMedia(asset: Asset) {
    for (const thumb of [true, false]) {
      try {
        const { dir, file } = await this.location(asset, thumb, false);
        await dir.removeEntry(file);
      } catch (err) {
        if (!isMissing(err)) throw err;
      }
    }
  }

  async persist(change: Change, media: Map<string, Media>, catalog: Catalog) {
    return locked(this.id, async () => {
      const [header, records] = await Promise.all([readHeader(this.dir), listRecords(this.index)]);
      if (!header) throw missingHeader();
      if (header.id !== this.id || (records.at(-1)?.rev ?? 0) !== this.revision) throw conflict();
      if (!records.length) await requireEmptyMedia(this.dir);
      const put = change.put ?? [];
      if (media.size)
        await eachLimit(put, 4, async (asset) => {
          const files = media.get(asset.id);
          if (files) await this.saveMedia(asset, files);
        });
      const rev = this.revision + 1;
      const full = rev % consolidateEvery === 0 || !!change.remove?.length;
      let saved = change;
      if (full) {
        const next = { ...catalog, assets: new Map(catalog.assets) };
        applyChange(next, change);
        saved = { put: [...next.assets.values()], folders: next.folders, smart: next.smart };
      }
      const name = (full ? 'full-' : 'delta-') + String(rev).padStart(10, '0') + '.json';
      // Publish metadata only after both blobs exist. Remove old files only after commit.
      try {
        await writeFile(this.index, name, encodeRecord(rev, saved));
      } catch (err) {
        if (!records.length && media.size) await requireEmptyMedia(this.dir);
        throw err;
      }
      this.revision = rev;
      let warnings = 0;
      if (full)
        await eachLimit(records, 4, async (record) => {
          try {
            await this.index.removeEntry(record.name);
          } catch {
            warnings++;
          }
        });
      await eachLimit(change.remove ?? [], 4, async (id) => {
        const asset = catalog.assets.get(id);
        if (asset)
          try {
            await this.deleteMedia(asset);
          } catch {
            warnings++;
          }
      });
      return warnings;
    });
  }
}

const browserChoice = 'qitu.browser.storage';
export async function browserStore(): Promise<Store> {
  let preferred: string | null = null;
  try {
    preferred = localStorage.getItem(browserChoice);
  } catch {
    /* Some private contexts disallow localStorage. */
  }
  let root: Directory | undefined;
  if (preferred !== 'indexeddb') {
    try {
      root = await navigator.storage?.getDirectory?.();
    } catch {
      /* Only an unavailable OPFS root permits a new IndexedDB library. */
    }
    if (!root && preferred === 'opfs')
      throw new Error('无法访问上次的浏览器目录，请恢复浏览器存储权限');
  }
  // localStorage may have been cleared independently. If OPFS has become
  // available since the last visit, prefer existing data to a new empty library.
  if (root && !preferred && (await IndexedStore.exists())) {
    let directory;
    try {
      directory = await root.getDirectoryHandle(folderName);
    } catch (err) {
      if (!isMissing(err)) throw err;
    }
    if (!directory && !(await optionalFile(root, marker))) preferred = 'indexeddb';
  }
  const store =
    root && preferred !== 'indexeddb'
      ? await FolderStore.open(root, 'browser', preferred === 'opfs')
      : await IndexedStore.open(preferred === 'indexeddb');
  try {
    localStorage.setItem(browserChoice, store instanceof FolderStore ? 'opfs' : 'indexeddb');
  } catch {
    /* Storage itself can still work. */
  }
  return store;
}
export async function pickStore() {
  const picker = (
    window as Window & {
      showDirectoryPicker?: (options: { mode: 'readwrite' }) => Promise<Directory>;
    }
  ).showDirectoryPicker;
  if (!picker) throw new Error('请使用桌面版 Chrome 或 Edge 打开文件夹素材库');
  const parent = await picker.call(window, { mode: 'readwrite' });
  return FolderStore.open(parent);
}
