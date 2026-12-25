// SPDX-License-Identifier: AGPL-3.0-only
// Runs only against the temporary profile created in persistence-browser.mjs.
export async function pagesBrowser(page) {
  await page.evaluate(async () => {
    const { Library, IndexedStore, browserStore, emptyFilters } = StorageTests;
    const assert = (ok, reason) => {
      if (!ok) throw new Error(reason);
    };
    const request = (r) =>
      new Promise((resolve, reject) => {
        r.onsuccess = () => resolve(r.result);
        r.onerror = () => reject(r.error);
      });
    const db = await request(indexedDB.open('qitu-browser-library', 1));
    const update = (fn) =>
      new Promise((resolve, reject) => {
        const tx = db.transaction(['assets', 'metadata'], 'readwrite');
        tx.oncomplete = resolve;
        tx.onabort = () => reject(tx.error);
        fn(tx.objectStore('assets'), tx.objectStore('metadata'));
      });
    const meta = (key) => request(db.transaction('metadata').objectStore('metadata').get(key));
    const key = 'asset-pages-v1';
    const count = 8301;
    const sample = [...(await browserStore()).initial.assets.values()][0];
    const rows = Array.from({ length: count }, (_, i) => ({
      ...sample,
      id: i.toString(16).padStart(64, '0'),
      name: '样本' + i,
      favorite: false,
    }));
    const header = { id: 'v1-fixture', revision: 1, count };
    await update((assets, settings) => {
      for (const row of rows) assets.put(row);
      settings.put(header, 'header');
    });
    // Count actual reads of original rows. Loading a healthy snapshot should
    // still check the row count, without copying every record to JavaScript.
    const original = IDBObjectStore.prototype.getAll;
    let full = 0;
    IDBObjectStore.prototype.getAll = function (...args) {
      if (this.name === 'assets') full++;
      return original.apply(this, args);
    };
    async function open(expected, check = () => {}) {
      full = 0;
      const store = await IndexedStore.open(true);
      try {
        assert(store.initial.assets.size === count, 'incorrect row count');
        assert(full > 0 === expected, 'unexpected cache path');
        check(store.initial.assets);
      } finally {
        store.close();
      }
    }
    const lib = await Library.open(await IndexedStore.open(true));
    const baseline = new Library(lib.store);
    assert(lib.summary.total === count && lib.summary.starred === 0, 'incorrect counts');
    const order = (index) => index.query(emptyFilters, lib.catalog).map((item) => item.id);
    assert(order(lib.index).join() === order(baseline.index).join(), 'unstable search ordering');
    const until = performance.now() + 9000;
    while (!(await meta([key]))) {
      assert(performance.now() < until, 'snapshot did not finish');
      await new Promise(requestAnimationFrame);
    }
    await open(false);
    const first = rows[0].id;
    await lib.edit([first], '收藏', () => ({ favorite: true }));
    await open(false, (items) => assert(items.get(first).favorite, 'ignored newer row'));
    const pageKey = [key, 1];
    const pageData = await meta(pageKey);
    await update((_, settings) => settings.delete(pageKey));
    await open(true);
    await update((_, settings) => settings.put(pageData.replace('样本', '破损'), pageKey));
    await open(true, (items) =>
      assert(items.get(rows[512].id).name === '样本512', 'corrupt page won'),
    );
    await update((_, settings) => settings.put(pageData, pageKey));
    await update((assets) => assets.delete(rows[1].id));
    const missing = await IndexedStore.open(true).then(
      (store) => {
        store.close();
        return false;
      },
      () => true,
    );
    assert(missing, 'missing authoritative row masked by cache');
    await update((assets) => assets.put(rows[1]));
    const put = IDBObjectStore.prototype.put;
    let denied = 0;
    IDBObjectStore.prototype.put = function (value, k) {
      if (Array.isArray(k) && k[0] === key) {
        denied++;
        throw new DOMException('full', 'QuotaExceededError');
      }
      return put.apply(this, arguments);
    };
    await lib.edit([first], '备注', () => ({ note: '正式保存' }));
    await open(true, (items) =>
      assert(items.get(first).note === '正式保存', 'cache quota rolled back an edit'),
    );
    assert(denied === 1, 'optional write not exercised');
    IDBObjectStore.prototype.put = put;
    await lib.edit([first], '备注', () => ({ note: '正常编辑' }));
    await open(false);
    // An older v1 client advances only the authoritative revision.
    const current = await meta('header');
    await update((assets, settings) => {
      assets.put({ ...rows[1], note: '旧版更新' });
      settings.put({ ...current, revision: current.revision + 1 }, 'header');
    });
    await open(true, (items) =>
      assert(items.get(rows[1].id).note === '旧版更新', 'stale snapshot'),
    );
    lib.store.close();
    const fresh = new Library(await IndexedStore.open(true));
    // Observe the actual first background read, then interleave a foreground
    // edit. The optional transaction must abort without losing the edit.
    const keys = IDBObjectStore.prototype.getAllKeys;
    let cancelled = false;
    await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error('No background index read')), 8000);
      IDBObjectStore.prototype.getAllKeys = function (...args) {
        const req = keys.apply(this, args);
        if (this.name === 'assets') {
          IDBObjectStore.prototype.getAllKeys = keys;
          clearTimeout(timeout);
          this.transaction.addEventListener('abort', () => (cancelled = true));
          fresh.edit([first], '备注', () => ({ note: '前台优先' })).then(resolve, reject);
        }
        return req;
      };
    });
    assert(cancelled && fresh.get(first).note === '前台优先', 'edit lost during snapshot');
    await fresh.trash([first]);
    await fresh.purge([first]);
    assert(!(await meta([key])) && !(await meta(pageKey)), 'purge left cached records');
    let retried = 0;
    IDBObjectStore.prototype.put = function () {
      if (this.name === 'assets' && ++retried === 1)
        throw new DOMException('full', 'QuotaExceededError');
      return put.apply(this, arguments);
    };
    await fresh.edit([rows[1].id], '备注', () => ({ note: '重试成功' }));
    assert(retried === 2 && fresh.get(rows[1].id).note === '重试成功', 'quota retry failed');
    IDBObjectStore.prototype.put = put;
    fresh.store.close();
    IDBObjectStore.prototype.getAll = original;
    db.close();
  });
  console.log('旧版索引、缓存命中、损坏回退、写入限额及彻底删除验证通过');
}
