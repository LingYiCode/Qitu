// SPDX-License-Identifier: AGPL-3.0-only
import {
  applyChange,
  createFolder,
  descendantIds,
  isVideo,
  newId,
  normalize,
  uniqueNames,
  validateChange,
  type Asset,
  type Mark,
  type ImportTarget,
  type Catalog,
  type Change,
  type Filters,
  type Folder,
} from '../core/model.ts';
import type { RenamePlan } from '../core/rename.ts';
import { renameFilterTag } from '../core/rules.ts';
import { Counts, SearchIndex } from '../core/search.ts';
import { yieldToBrowser } from './schedule.ts';
import type { Media, Store } from './store.ts';

export type Incoming = ImportTarget & { id: string; asset?: Asset; media?: Media };
export type ImportStats = { added: number; duplicates: number; restored: number };
type Task = { change: Change; label?: string; media?: Map<string, Media>; undo?: boolean };
type History = { label: string; inverse: Change };

const batchThreshold = 8192;

async function eachBatch(
  items: Iterable<Asset>,
  visit: (put: Asset[]) => void,
  start = performance.now(),
) {
  let batch: Asset[] = [];
  for (const item of items) {
    batch.push(item);
    if (batch.length < 2048) continue;
    visit(batch);
    batch = [];
    if (performance.now() - start >= 6) {
      await yieldToBrowser();
      start = performance.now();
    }
  }
  if (batch.length) visit(batch);
}

export class Library {
  readonly store: Store;
  readonly catalog: Catalog;
  readonly index: SearchIndex;
  private counts: Counts;
  get summary() {
    return this.counts.value;
  }
  private history: History[] = [];
  private pending = Promise.resolve();
  private revision = 0;
  private listeners = new Set<() => void>();
  private saveListeners = new Set<(saving: boolean) => void>();
  saving = 0;
  warnings = 0;
  constructor(store: Store, prepared?: { counts: Counts; index: SearchIndex }) {
    this.store = store;
    this.catalog = store.initial;
    this.counts = prepared?.counts ?? new Counts(this.catalog);
    this.index = prepared?.index ?? new SearchIndex(this.catalog.assets.values());
  }
  // Publish only a complete library. Build the same search rows and counts in
  // short slices while the opening screen is still interactive.
  static async open(store: Store) {
    const { assets } = store.initial;
    if (assets.size < batchThreshold) return new Library(store);
    const empty = { ...store.initial, assets: new Map<string, Asset>() };
    const now = Date.now();
    const counts = new Counts(empty, now);
    const index = new SearchIndex([]);
    await eachBatch(assets.values(), (put) => {
      counts.update(empty, { put }, now);
      index.update(put);
    });
    return new Library(store, { counts, index });
  }
  subscribe = (fn: () => void) => {
    this.listeners.add(fn);
    return () => {
      this.listeners.delete(fn);
    };
  };
  watchSaving(fn: (saving: boolean) => void) {
    this.saveListeners.add(fn);
    fn(this.saving > 0);
    return () => this.saveListeners.delete(fn);
  }
  snapshot = () => this.revision;
  get undoLabel() {
    return this.history.at(-1)?.label;
  }
  get hasContents() {
    const { assets, folders, smart } = this.catalog;
    return !!(assets.size || folders.length || smart.length);
  }
  get needsBackup() {
    return this.store.kind === 'memory' && this.hasContents;
  }
  get(id: string) {
    return this.catalog.assets.get(id);
  }
  read(item: Asset, thumbnail = false) {
    return this.store.get(item, thumbnail);
  }

  // Compute edits inside the queue so a slow write cannot overwrite a more recent edit.
  private run(makeTask: (catalog: Catalog) => Task | undefined) {
    if (++this.saving === 1) this.saveListeners.forEach((fn) => fn(true));
    const job = this.pending
      .then(async () => {
        const catalog = this.catalog;
        const start = performance.now();
        const task = makeTask(catalog);
        if (!task) return;
        const { change, media, label, undo } = task;
        if (!change.put?.length && !change.remove?.length && !change.folders && !change.smart)
          return;
        // Yield only while validating private changes. The queue stays locked
        // until persistence, history, counts and the index all agree.
        if (change.put && change.put.length >= batchThreshold) {
          const { put, ...rest } = change;
          validateChange(rest);
          await eachBatch(put, (batch) => validateChange({ put: batch }), start);
        } else validateChange(change);
        this.warnings += await this.store.persist(change, media ?? new Map(), catalog);
        if (label) {
          const inverse: Change = {};
          if (change.put)
            inverse.put = change.put.map((a) => catalog.assets.get(a.id)!).filter(Boolean);
          if (change.folders) inverse.folders = catalog.folders;
          if (change.smart) inverse.smart = catalog.smart;
          this.history.push({ label, inverse });
          if (this.history.length > 30) this.history.shift();
        } else if (undo) this.history.pop();
        else this.history = [];
        this.counts = this.counts.update(catalog, change);
        applyChange(catalog, change);
        this.index.update(change.put, change.remove);
        this.revision++;
        this.listeners.forEach((fn) => fn());
      })
      .finally(() => {
        if (--this.saving === 0) this.saveListeners.forEach((fn) => fn(false));
      });
    this.pending = job.catch(() => {});
    return job;
  }
  async undo(expectedRevision?: number) {
    let label: string | undefined;
    await this.run(() => {
      if (expectedRevision !== undefined && this.revision !== expectedRevision)
        throw new Error('素材库已变动，请关闭窗口后检查撤销记录');
      const task = this.history.at(-1);
      if (!task) return;
      label = task.label;
      return { change: task.inverse, undo: true };
    });
    return label;
  }
  edit(ids: string[], label: string, fn: (item: Asset, index: number) => Partial<Asset>) {
    return this.run((catalog) => {
      const put: Asset[] = [];
      for (const id of new Set(ids)) {
        const item = catalog.assets.get(id);
        if (!item) continue;
        const updates = fn(item, put.length);
        put.push({ ...item, ...updates, id: item.id, ext: item.ext, modified: Date.now() });
      }
      return { change: { put }, label };
    });
  }
  renameMany(changes: RenamePlan['changes']) {
    return this.run((catalog) => {
      const put: Asset[] = [];
      const modified = Date.now();
      for (const [id, { before, after }] of changes) {
        const a = catalog.assets.get(id);
        if (!a || a.removed || a.name !== before) throw new Error('素材已变动，请重新选择后预览');
        if (!after.trim() || after.length > 240) throw new Error('名称须为 1 至 240 个字符');
        put.push({ ...a, name: after, modified });
      }
      return { change: { put }, label: '批量重命名' };
    });
  }
  saveMark(id: string, mark: Mark) {
    const adding = !mark.id;
    const text = mark.text.trim();
    const next = { ...mark, text, id: mark.id || newId() };
    return this.edit(
      [id],
      adding ? (mark.kind === 'time' ? '添加视频笔记' : '添加区域标注') : '编辑标注',
      (a) => {
        if (a.removed) throw new Error('请先恢复素材');
        if (!text) throw new Error('请填写标注内容');
        const marks = [...(a.marks ?? [])];
        if (adding) marks.push(next);
        else {
          const index = marks.findIndex((m) => m.id === mark.id);
          if (index < 0) throw new Error('这条标注已删除');
          marks[index] = next;
        }
        if (mark.kind === 'time')
          marks.sort((a, b) => (a.kind === 'time' && b.kind === 'time' ? a.time - b.time : 0));
        return { marks };
      },
    );
  }
  removeMark(id: string, markId: string) {
    return this.edit([id], '删除标注', (a) => {
      if (a.removed) throw new Error('请先恢复素材');
      return { marks: a.marks?.filter((m) => m.id !== markId) };
    });
  }
  mergeImages(keep: Asset, selected: readonly Asset[]) {
    const sources = [keep, ...selected];
    return this.run((catalog) => {
      if (sources.length < 2) throw new Error('请选择要合并的图片');
      const ids = new Set<string>();
      for (const item of sources) {
        // The scan captures immutable records. Check inside the write queue so
        // a pending edit, removal or import cannot be overwritten by old results.
        if (!item || catalog.assets.get(item.id) !== item || item.removed)
          throw new Error('图片已变动，请重新扫描');
        if (isVideo(item.ext) || ids.has(item.id)) throw new Error('请选择不同的图片');
        ids.add(item.id);
      }
      const modified = Date.now();
      const tags: string[] = [];
      const folders = new Set<string>();
      const notes = new Set<string>();
      const links = new Set<string>();
      let rating = 0;
      let favorite = false;
      for (const item of sources) {
        for (const tag of item.tags) tags.push(tag);
        for (const id of item.folders) folders.add(id);
        if (item.note.trim()) notes.add(item.note);
        if (item.source.trim()) links.add(item.source);
        // A different crop may share a fingerprint. Keep region coordinates
        // only on their own original and copy the text with its provenance.
        if (item !== keep && item.marks?.length)
          notes.add(
            item.name + '.' + item.ext + ' · 标注\n' + item.marks.map((m) => m.text).join('\n'),
          );
        rating = Math.max(rating, item.rating);
        favorite ||= item.favorite;
      }
      const source = links.values().next().value ?? '';
      for (const link of links) if (link !== source) notes.add(link);
      const merged: Asset = {
        ...keep,
        modified,
        tags: uniqueNames(tags),
        folders: [...folders],
        rating,
        favorite,
        source,
        note: [...notes].join('\n\n'),
      };
      const put = [
        merged,
        ...sources.slice(1).map((item) => ({ ...item, removed: modified, modified })),
      ];
      return { change: { put }, label: '合并相似图片' };
    });
  }
  trash(ids: string[], removed = true) {
    return this.edit(ids, removed ? '移入回收站' : '恢复素材', () => ({
      removed: removed ? Date.now() : 0,
    }));
  }
  purge(ids: string[]) {
    return this.run((catalog) => ({
      change: { remove: [...new Set(ids)].filter((id) => catalog.assets.get(id)?.removed) },
    }));
  }
  tag(ids: string[], tags: string[], remove = false) {
    const clean = uniqueNames(tags);
    return this.edit(ids, remove ? '移除标签' : '添加标签', (a) => ({
      tags: remove
        ? a.tags.filter((tag) => !clean.includes(tag))
        : uniqueNames([...a.tags, ...clean]),
    }));
  }
  assign(ids: string[], folder: string, remove = false) {
    return this.edit(ids, remove ? '移出文件夹' : '加入文件夹', (a) => {
      if (!this.catalog.folders.some((f) => f.id === folder)) throw new Error('文件夹不存在');
      return {
        folders: remove
          ? a.folders.filter((id) => id !== folder)
          : [...new Set([...a.folders, folder])],
      };
    });
  }
  async addFolder(name: string, parent = '') {
    let added: Folder | undefined;
    await this.run((c) => {
      added = createFolder(c.folders, name, parent);
      return { change: { folders: [...c.folders, added] }, label: '新建文件夹' };
    });
    return added!;
  }
  updateFolder(id: string, name: string, parent: string) {
    return this.run((c) => {
      const ids = descendantIds(c.folders, id);
      if (ids.has(parent)) throw new Error('不能移入自身或子文件夹');
      const folder = createFolder(
        c.folders.filter((f) => f.id !== id),
        name,
        parent,
      );
      return {
        change: { folders: c.folders.map((f) => (f.id === id ? { ...folder, id } : f)) },
        label: '修改文件夹',
      };
    });
  }
  removeFolder(id: string) {
    return this.run((c) => {
      const ids = descendantIds(c.folders, id);
      const put: Asset[] = [];
      for (const a of c.assets.values()) {
        if (a.folders.some((f) => ids.has(f)))
          put.push({ ...a, folders: a.folders.filter((f) => !ids.has(f)) });
      }
      const smart = c.smart.filter(
        (s) => s.filters.scope !== 'folder' || !ids.has(s.filters.folder),
      );
      return {
        change: { put, folders: c.folders.filter((f) => !ids.has(f.id)), smart },
        label: '移除文件夹',
      };
    });
  }
  saveSmart(name: string, filters: Filters, id = newId()) {
    return this.run((c) => {
      if (!name.trim() || c.smart.some((f) => f.id !== id && normalize(f.name) === normalize(name)))
        throw new Error('请输入未使用的智能文件夹名称');
      const entry = { id, name: name.trim(), filters };
      return {
        change: { smart: [...c.smart.filter((f) => f.id !== id), entry] },
        label: '保存智能文件夹',
      };
    });
  }
  removeSmart(id: string) {
    return this.run((c) => ({
      change: { smart: c.smart.filter((f) => f.id !== id) },
      label: '移除智能文件夹',
    }));
  }
  modifyTag(from: string, to: string) {
    return this.run((c) => {
      const put: Asset[] = [];
      const replace = (tags: string[]) => uniqueNames(tags.map((tag) => (tag === from ? to : tag)));
      for (const a of c.assets.values())
        if (a.tags.includes(from)) put.push({ ...a, tags: replace(a.tags) });
      const smart = c.smart.map((s) => ({
        ...s,
        filters: { ...s.filters, ...renameFilterTag(s.filters, from, to) },
      }));
      return { change: { put, smart }, label: to ? '重命名标签' : '删除标签' };
    });
  }
  async ingest(items: Incoming[], folder = '', tags: string[] = []): Promise<ImportStats> {
    const stats: ImportStats = { added: 0, duplicates: 0, restored: 0 };
    await this.run((c) => {
      if (folder && !c.folders.some((f) => f.id === folder)) throw new Error('目标文件夹已删除');
      const folders = [...c.folders];
      const folderMap = new Map(folders.map((f) => [f.parent + '|' + normalize(f.name), f.id]));
      const puts = new Map<string, Asset>(),
        media = new Map<string, Media>();
      function resolvePath(path: string[]) {
        let parent = folder;
        for (const part of path) {
          const name = part.trim().slice(0, 120);
          if (!name) continue;
          const key = parent + '|' + normalize(name);
          let id = folderMap.get(key);
          if (!id) {
            id = newId();
            folders.push({ id, name, parent });
            folderMap.set(key, id);
          }
          parent = id;
        }
        return parent;
      }
      for (const entry of items) {
        const parents = [entry.path, ...(entry.morePaths ?? [])].map(resolvePath).filter(Boolean);
        const additions = [...tags, ...(entry.fields?.tags ?? [])];
        const old = puts.get(entry.id) ?? c.assets.get(entry.id);
        const item = old ?? entry.asset;
        if (!item || item.id !== entry.id) throw new Error('无法找到导入素材');
        if (old) {
          if (old.removed) stats.restored++;
          else stats.duplicates++;
          if (
            !old.removed &&
            parents.every((parent) => old.folders.includes(parent)) &&
            additions.every((tag) => old.tags.includes(tag))
          )
            continue;
        } else {
          if (!entry.media) throw new Error('缺少原始文件');
          media.set(item.id, entry.media);
          stats.added++;
        }
        puts.set(item.id, {
          ...item,
          ...(!old ? entry.fields : undefined),
          removed: 0,
          tags: uniqueNames([...item.tags, ...additions]),
          folders: parents.length ? [...new Set([...item.folders, ...parents])] : item.folders,
        });
      }
      const change: Change = { put: [...puts.values()] };
      if (folders.length !== c.folders.length) change.folders = folders;
      return { change, media };
    });
    return stats;
  }

  async copyTo(target: Library, onProgress: (count: number) => void) {
    if (target.hasContents) throw new Error('请选择没有素材库的空目录');
    await this.pending;
    const items = [...this.catalog.assets.values()];
    await target.run(() => ({
      change: { folders: this.catalog.folders, smart: this.catalog.smart },
    }));
    for (let i = 0; i < items.length; i += 24) {
      const put = items.slice(i, i + 24);
      const media = new Map<string, Media>();
      await Promise.all(
        put.map(async (item) => {
          const [original, thumbnail] = await Promise.all([this.read(item), this.read(item, true)]);
          media.set(item.id, { original, thumbnail });
        }),
      );
      await target.run(() => ({ change: { put }, media }));
      onProgress(i + put.length);
    }
  }
}
