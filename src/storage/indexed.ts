// SPDX-License-Identifier: AGPL-3.0-only
import {
  applyChange,
  newCatalog,
  newId,
  validateChange,
  type Asset,
  type Catalog,
  type Change,
} from '../core/model.ts';
import type { Media, Store } from './store.ts';

const database = 'qitu-browser-library';
const metadata = 'metadata';
const assets = 'assets';
const originals = 'originals';
const thumbnails = 'thumbnails';
const tables = [metadata, assets, originals, thumbnails];
const missing = () => new Error('找不到上次的浏览器素材库，请检查浏览器配置或恢复备份');
const invalid = () => new Error('浏览器素材库的索引不完整，请检查备份');

type Header = { id: string; revision: number; count: number };
function validHeader(h: Header) {
  return (
    !!h &&
    typeof h.id === 'string' &&
    !!h.id &&
    Number.isSafeInteger(h.revision) &&
    h.revision >= 0 &&
    Number.isSafeInteger(h.count) &&
    h.count >= 0
  );
}

function connect(existing: boolean): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    let failed = false;
    const request = indexedDB.open(database, 1);
    request.onblocked = () => {
      failed = true;
      reject(new Error('请关闭其他栖图窗口后再打开浏览器素材库'));
    };
    request.onerror = () => reject(request.error);
    request.onupgradeneeded = () => {
      if (existing || failed) {
        request.transaction!.abort();
        reject(missing());
        return;
      }
      const db = request.result;
      const settings = db.createObjectStore(metadata);
      settings.add({ id: newId(), revision: 0, count: 0 }, 'header');
      settings.add([], 'folders');
      settings.add([], 'smart');
      db.createObjectStore(assets, { keyPath: 'id' });
      db.createObjectStore(originals);
      db.createObjectStore(thumbnails);
    };
    request.onsuccess = () => {
      const db = request.result;
      if (failed || !tables.every((name) => db.objectStoreNames.contains(name))) {
        db.close();
        reject(invalid());
        return;
      }
      db.onversionchange = () => db.close();
      resolve(db);
    };
  });
}

function completed(tx: IDBTransaction) {
  return new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error ?? new Error('浏览器素材库事务已取消'));
  });
}

// Chromium can deny OPFS to file:// documents even when IndexedDB accepts
// persistent blobs. Keep those blobs in separate stores for on-demand reads.
export class IndexedStore implements Store {
  readonly kind = 'browser';
  readonly name = '浏览器素材库';
  readonly initial = newCatalog();
  private db: IDBDatabase;
  private header: Header;

  private constructor(db: IDBDatabase, header: Header) {
    this.db = db;
    this.header = header;
  }

  static async exists() {
    try {
      return (await indexedDB.databases()).some((info) => info.name === database);
    } catch {
      return false;
    }
  }

  static async open(existing = false) {
    const db = await connect(existing);
    try {
      const tx = db.transaction([metadata, assets], 'readonly');
      const meta = tx.objectStore(metadata);
      const header = meta.get('header'),
        folders = meta.get('folders'),
        smart = meta.get('smart');
      const records = tx.objectStore(assets).getAll();
      await completed(tx);
      if (
        !validHeader(header.result) ||
        records.result.length !== header.result.count ||
        !Array.isArray(folders.result) ||
        !Array.isArray(smart.result)
      )
        throw invalid();
      const snapshot = { put: records.result, folders: folders.result, smart: smart.result };
      validateChange(snapshot);
      const store = new IndexedStore(db, header.result);
      applyChange(store.initial, snapshot);
      return store;
    } catch (err) {
      db.close();
      throw err;
    }
  }

  close() {
    this.db.close();
  }

  async get(asset: Asset, thumbnail: boolean) {
    const area = thumbnail ? thumbnails : originals;
    const tx = this.db.transaction(area, 'readonly');
    const req = tx.objectStore(area).get(asset.id);
    await completed(tx);
    if (!(req.result instanceof Blob)) throw new Error('浏览器素材库缺少文件，请检查备份');
    return req.result;
  }

  async persist(change: Change, media: Map<string, Media>, catalog: Catalog) {
    const remove = change.remove ?? [];
    // Check the revision and enqueue all writes while the same read-write
    // transaction is active. No partial media or metadata survives an abort.
    const tx = this.db.transaction(
      media.size || remove.length ? tables : [metadata, assets],
      'readwrite',
      { durability: 'strict' },
    );
    const settings = tx.objectStore(metadata);
    const records = tx.objectStore(assets);
    const current = settings.get('header');
    const next = { ...this.header, revision: this.header.revision + 1 };
    let failure: unknown;
    current.onsuccess = () => {
      try {
        const header: Header = current.result;
        if (!validHeader(header)) throw invalid();
        if (
          header.id !== this.header.id ||
          header.revision !== this.header.revision ||
          header.count !== catalog.assets.size
        )
          throw new Error('素材库已在其他窗口更新，请重新打开该库');
        for (const asset of change.put ?? []) {
          const pair = media.get(asset.id);
          if (!catalog.assets.has(asset.id)) {
            if (!pair) throw new Error('缺少待保存的原件或缩略图');
            next.count++;
          }
          if (pair) {
            tx.objectStore(originals).put(pair.original, asset.id);
            tx.objectStore(thumbnails).put(pair.thumbnail, asset.id);
          }
          records.put(asset);
        }
        for (const id of remove) {
          if (catalog.assets.has(id)) next.count--;
          records.delete(id);
          tx.objectStore(originals).delete(id);
          tx.objectStore(thumbnails).delete(id);
        }
        if (change.folders) settings.put(change.folders, 'folders');
        if (change.smart) settings.put(change.smart, 'smart');
        settings.put(next, 'header');
      } catch (err) {
        failure = err;
        tx.abort();
      }
    };
    try {
      await completed(tx);
    } catch (err) {
      if (failure) throw failure;
      if (err instanceof DOMException && err.name === 'QuotaExceededError')
        throw new Error('浏览器存储空间不足，请复制素材库到本地文件夹');
      throw err;
    }
    this.header = next;
    return 0;
  }
}
