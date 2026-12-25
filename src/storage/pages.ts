// SPDX-License-Identifier: AGPL-3.0-only
import {
  applyChange,
  validateChange,
  validId,
  type Asset,
  type Catalog,
  type Change,
} from '../core/model.ts';

export type Header = { id: string; revision: number; count: number };
export type Manifest = Header & { checks: number[]; edited: string[] };
const first = 8192,
  block = 512,
  group = 8,
  maxEdits = 256;
const key = 'asset-pages-v1';
const allPages = () => IDBKeyRange.bound([key], [key, []]);
const invalid = () => new Error('浏览器素材库的索引不完整，请检查备份');

export function read<T>(request: IDBRequest<T>) {
  return new Promise<T>((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}
export function completed(tx: IDBTransaction) {
  return new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error ?? new Error('浏览器素材库事务已取消'));
  });
}
function same(a: Header, b: Header) {
  return a?.id === b.id && a.revision === b.revision && a.count === b.count;
}
// A checksum handles accidental damage, including changes that still parse.
function checksum(text: string) {
  let n = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) n = Math.imul(n ^ text.charCodeAt(i), 0x01000193);
  return n;
}
function pack(data: Manifest) {
  const text = JSON.stringify(data);
  return { text, hash: checksum(text) };
}
function unpack(value: { text: string; hash: number }, header: Header): Manifest | undefined {
  if (!value || typeof value.text !== 'string' || checksum(value.text) !== value.hash) return;
  const data: Manifest = JSON.parse(value.text);
  if (
    same(data, header) &&
    Array.isArray(data.checks) &&
    data.checks.length === Math.ceil(header.count / block) &&
    Array.isArray(data.edited) &&
    data.edited.length <= maxEdits &&
    data.edited.every(validId)
  )
    return data;
}

// The v1 row store remains authoritative. Optional pages live entirely inside
// metadata. Old clients invalidate them simply by advancing the revision.
export class AssetPages {
  private db: IDBDatabase;
  private catalog: Catalog;
  private manifest?: Manifest;
  private timer?: ReturnType<typeof setTimeout>;
  private building?: IDBTransaction;
  constructor(db: IDBDatabase, catalog: Catalog) {
    this.db = db;
    this.catalog = catalog;
  }

  async load(tx: IDBTransaction, header: Header) {
    const records = tx.objectStore('assets'),
      meta = tx.objectStore('metadata');
    const items = this.catalog.assets;
    if (header.count >= first) {
      try {
        const cache = unpack(await read(meta.get([key])), header);
        if (cache) {
          const fetchPages = (start: number) =>
            meta.getAll(IDBKeyRange.bound([key, start], [key, start + group], false, true));
          let pending = fetchPages(0);
          for (let i = 0; i < cache.checks.length; i += group) {
            const end = Math.min(i + group, cache.checks.length);
            const blocks = await read(pending);
            if (end < cache.checks.length) pending = fetchPages(end);
            if (blocks.length !== end - i) throw invalid();
            for (const [j, text] of blocks.entries()) {
              if (typeof text !== 'string' || checksum(text) !== cache.checks[i + j])
                throw invalid();
              const put: Asset[] = JSON.parse(text);
              if (
                !Array.isArray(put) ||
                put.length !== Math.min(block, header.count - (i + j) * block)
              )
                throw invalid();
              validateChange({ put });
              applyChange(this.catalog, { put });
            }
          }
          if (items.size !== header.count) throw invalid();
          // Small edits only record the affected IDs. Read their current rows in
          // this same transaction instead of rewriting complete pages on a click.
          if (cache.edited.length) {
            const put = await Promise.all(cache.edited.map((id) => read(records.get(id))));
            validateChange({ put });
            if (put.some((item, i) => item.id !== cache.edited[i] || !items.has(item.id)))
              throw invalid();
            applyChange(this.catalog, { put });
          }
          this.manifest = cache;
          return;
        }
      } catch (err) {
        if (err instanceof DOMException) throw err;
        items.clear();
      }
    }
    // A single getAll() can stall the renderer while decoding 100k objects.
    if (!header.count) return;
    const limit = 6144;
    let pending = records.getAll(undefined, limit);
    while (items.size < header.count) {
      const put: Asset[] = await read(pending);
      if (!put.length) throw invalid();
      if (items.size + put.length < header.count)
        pending = records.getAll(IDBKeyRange.lowerBound(put.at(-1)!.id, true), limit);
      validateChange({ put });
      applyChange(this.catalog, { put });
    }
    if (items.size !== header.count) throw invalid();
  }

  stop() {
    clearTimeout(this.timer);
    try {
      this.building?.abort();
    } catch {
      /* The transaction already committed. */
    }
  }

  // Never leave deleted item metadata behind in a stale page.
  clear(meta: IDBObjectStore) {
    meta.delete(allPages());
    this.manifest = undefined;
  }

  // Piggyback a small edit list on the existing transaction. A failed
  // optional request leaves an older revision, which cannot be used on open.
  edits(meta: IDBObjectStore, header: Header, change: Change) {
    const previous = this.manifest;
    if (!previous || header.count !== previous.count || (change.put?.length ?? 0) > maxEdits)
      return;
    const edited = [...new Set([...previous.edited, ...(change.put ?? []).map((a) => a.id)])];
    if (edited.length > maxEdits) return;
    const next = { ...previous, revision: header.revision, edited };
    try {
      const request = meta.put(pack(next), [key]);
      request.onerror = (event) => event.preventDefault();
    } catch {
      /* The row edit must still commit. */
    }
    return next;
  }

  refresh(header: Header, delay = 220, manifest = this.manifest) {
    if (header.count < first) return;
    if (manifest && same(header, manifest)) {
      this.manifest = manifest;
      return;
    }
    this.manifest = undefined;
    this.timer = setTimeout(
      () => void this.save({ ...header, checks: [], edited: [] }).catch(() => {}),
      delay,
    );
  }

  private async save(data: Manifest) {
    const tx = this.db.transaction(['metadata', 'assets'], 'readwrite', {
      durability: 'relaxed',
    });
    this.building = tx;
    const done = completed(tx);
    try {
      const meta = tx.objectStore('metadata');
      if (!same(await read(meta.get('header')), data)) return;
      meta.delete(allPages());
      const records = tx.objectStore('assets');
      // Read just keys in canonical IDB order. Each request yields to input,
      // and a foreground edit can cancel this entire optional transaction.
      let from: IDBKeyRange | undefined;
      for (let n = 0; n < data.count; n += block * group) {
        const ids = await read(records.getAllKeys(from, block * group));
        if (ids.length !== Math.min(data.count - n, block * group)) throw invalid();
        for (let i = 0; i < ids.length; i += block) {
          const rows = ids.slice(i, i + block).map((id) => this.catalog.assets.get(id as string));
          if (rows.some((row) => !row)) throw invalid();
          const text = JSON.stringify(rows);
          meta.put(text, [key, data.checks.length]);
          data.checks.push(checksum(text));
        }
        from = IDBKeyRange.lowerBound(ids.at(-1)!, true);
      }
      meta.put(pack(data), [key]);
      await done;
      this.manifest = data;
    } catch {
      try {
        tx.abort();
      } catch {
        /* Already aborted, for example due to quota. */
      }
      await done.catch(() => {});
    } finally {
      if (tx === this.building) this.building = undefined;
    }
  }
}
