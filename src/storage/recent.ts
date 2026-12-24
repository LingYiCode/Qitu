// SPDX-License-Identifier: AGPL-3.0-only
import { FolderStore } from './store.ts';

type Grant = { mode: 'readwrite' };
type LocalHandle = FileSystemDirectoryHandle & {
  queryPermission: (options: Grant) => Promise<PermissionState>;
  requestPermission: (options: Grant) => Promise<PermissionState>;
};
export type Recent = { name: string; handle: LocalHandle };
async function record(value?: Recent | null) {
  return new Promise<Recent | undefined>((resolve, reject) => {
    const request = indexedDB.open('qitu-preferences', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('library');
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error('无法读取偏好设置'));
    request.onsuccess = () => {
      const db = request.result;
      try {
        const tx = db.transaction('library', value === undefined ? 'readonly' : 'readwrite');
        const store = tx.objectStore('library');
        const op =
          value === undefined
            ? store.get('recent')
            : value === null
              ? store.delete('recent')
              : store.put(value, 'recent');
        tx.oncomplete = () => {
          db.close();
          resolve(value === undefined ? op.result : undefined);
        };
        tx.onabort = () => {
          db.close();
          reject(tx.error);
        };
      } catch (err) {
        db.close();
        reject(err);
      }
    };
  });
}
export function remember(store: FolderStore | null) {
  // Private browsing may reject serialized directory handles. The disk library still works.
  return record(store ? { name: store.name, handle: store.handle as LocalHandle } : null).catch(
    () => {},
  );
}
export async function recall() {
  return record().catch(() => undefined);
}
export async function resume(recent: Recent, ask: boolean) {
  const grant: Grant = { mode: 'readwrite' };
  const permission = ask
    ? await recent.handle.requestPermission(grant)
    : await recent.handle.queryPermission(grant);
  if (permission !== 'granted') return null;
  return FolderStore.reopen(recent.handle);
}
