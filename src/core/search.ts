// SPDX-License-Identifier: AGPL-3.0-only
import {
  descendantIds,
  applyChange,
  type Change,
  isVideo,
  normalize,
  type Asset,
  type Catalog,
  type Filters,
  type SortKey,
} from './model.ts';
import { distance, hamming, toLab } from './color.ts';

export type Order = { key: SortKey; desc: boolean };
export const defaultOrder: Order = { key: 'created', desc: true };
const collator = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' });
export function parseQuery(text: string) {
  const wanted: string[] = [],
    excluded: string[] = [];
  for (const part of normalize(text).match(/-?"[^"]+"|\S+/g) ?? []) {
    const negative = part.startsWith('-') && part.length > 1;
    const term = (negative ? part.slice(1) : part).replace(/^"|"$/g, '');
    if (term) (negative ? excluded : wanted).push(term);
  }
  return { wanted, excluded };
}

export type Summary = {
  total: number;
  recent: number;
  loose: number;
  untagged: number;
  starred: number;
  trash: number;
  size: number;
  folders: Map<string, number>;
  tags: Map<string, number>;
  formats: Map<string, number>;
};
const blankSummary = (): Summary => ({
  total: 0,
  recent: 0,
  loose: 0,
  untagged: 0,
  starred: 0,
  trash: 0,
  size: 0,
  folders: new Map(),
  tags: new Map(),
  formats: new Map(),
});

function adjust(map: Map<string, number>, key: string, delta: number) {
  const count = (map.get(key) ?? 0) + delta;
  if (count) map.set(key, count);
  else map.delete(key);
}

// Keep counts in sync with committed records. Only rebuilding folder ancestry or the
// rolling seven-day boundary requires walking the entire catalog again.
export class Counts {
  value = blankSummary();
  private parents = new Map<string, string>();
  private seen = new Set<string>();
  private now: number;
  constructor(catalog: Catalog, now = Date.now()) {
    this.now = now;
    for (const f of catalog.folders) this.parents.set(f.id, f.parent);
    for (const item of catalog.assets.values()) this.add(item, 1);
  }
  private add(item: Asset, delta: number) {
    const s = this.value;
    s.size += item.size * delta;
    if (item.removed) {
      s.trash += delta;
      return;
    }
    s.total += delta;
    if (item.created >= this.now - 7 * 86400000) s.recent += delta;
    if (item.favorite) s.starred += delta;
    if (!item.folders.length) s.loose += delta;
    if (!item.tags.length) s.untagged += delta;
    adjust(s.formats, item.ext, delta);
    for (const tag of item.tags) adjust(s.tags, tag, delta);
    if (!item.folders.length) return;
    this.seen.clear();
    for (const folder of item.folders) {
      let id = folder;
      while (id && !this.seen.has(id)) {
        this.seen.add(id);
        adjust(s.folders, id, delta);
        id = this.parents.get(id) ?? '';
      }
    }
  }
  update(before: Catalog, change: Change, now = Date.now()) {
    if (change.folders || Math.abs(now - this.now) >= 60000) {
      const next = { ...before, assets: new Map(before.assets) };
      applyChange(next, change);
      return new Counts(next, now);
    }
    this.value = { ...this.value };
    for (const item of change.put ?? []) {
      const old = before.assets.get(item.id);
      if (old) this.add(old, -1);
      this.add(item, 1);
    }
    for (const id of change.remove ?? []) {
      const old = before.assets.get(id);
      if (old) this.add(old, -1);
    }
    return this;
  }
}
export function summarize(catalog: Catalog, now = Date.now()) {
  return new Counts(catalog, now).value;
}
type Key = SortKey | 'removed';
type Entry = { item: Asset; text: string; seq: number; colors?: ReturnType<typeof toLab>[] };
type Sorted = { key: Key; desc: boolean; rows: Entry[]; active?: Asset[] };
const searchText = (item: Asset) =>
  normalize([item.name + '.' + item.ext, ...item.tags, item.note, item.source].join('\n'));
function compare(key: Key) {
  if (key === 'name') return (a: Asset, b: Asset) => collator.compare(a.name, b.name);
  if (key === 'area') return (a: Asset, b: Asset) => a.width * a.height - b.width * b.height;
  return (a: Asset, b: Asset) => a[key] - b[key];
}
function comparator(view: Sorted) {
  const sign = view.desc ? -1 : 1;
  const cmp = compare(view.key);
  return (a: Entry, b: Entry) =>
    sign * cmp(a.item, b.item) || b.item.created - a.item.created || a.seq - b.seq;
}
function matchesShape(item: Asset, shape: string) {
  const aspect = item.width / item.height;
  if (shape === 'landscape') return aspect > 1;
  if (shape === 'portrait') return aspect < 1;
  if (shape === 'wide') return aspect >= 2;
  return aspect === 1;
}
function colors(row: Entry) {
  return (row.colors ??= row.item.colors.map(toLab));
}
function nearColor(row: Entry, point: ReturnType<typeof toLab>, threshold: number) {
  for (const swatch of colors(row)) if (distance(point, swatch) <= threshold) return true;
  return false;
}

export type SortRequest = { names: string[]; dates: Float64Array; desc: boolean };
export function sortNames({ names, dates, desc }: SortRequest) {
  const indexes = Uint32Array.from({ length: names.length }, (_, i) => i);
  const sign = desc ? -1 : 1;
  return indexes.sort(
    (a, b) => sign * collator.compare(names[a], names[b]) || dates[b] - dates[a] || a - b,
  );
}

function reinsert(view: Sorted, add: Entry[], del: Set<Entry>) {
  const rows = view.rows;
  if (del.size > 16) {
    let next = 0;
    for (const row of rows) if (!del.has(row)) rows[next++] = row;
    rows.length = next;
  } else {
    for (const item of del) {
      const index = rows.indexOf(item);
      if (index >= 0) rows.splice(index, 1);
    }
  }
  if (!add.length) return;
  const cmp = comparator(view);
  if (add.length > 96 || rows.length < 256) {
    view.rows = rows.concat(add).sort(cmp);
    return;
  }
  for (const item of add) {
    let lo = 0,
      hi = rows.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (cmp(rows[mid], item) < 0) lo = mid + 1;
      else hi = mid;
    }
    rows.splice(lo, 0, item);
  }
}

// Stable row references let metadata edits reuse sorted views without a full sort.
export class SearchIndex {
  private rows = new Map<string, Entry>();
  private views = new Map<string, Sorted>();
  private next = 0;
  private namesVersion = 0;
  constructor(items: Iterable<Asset>) {
    for (const item of items)
      this.rows.set(item.id, { item, text: searchText(item), seq: this.next++ });
  }
  private cache(view: Sorted) {
    const key = view.key + view.desc;
    this.views.delete(key);
    this.views.set(key, view);
    if (this.views.size > 4) this.views.delete(this.views.keys().next().value!);
    return view;
  }
  hasNames(desc: boolean) {
    return this.views.has('name' + desc);
  }
  async prepareNames(desc: boolean, sort: (request: SortRequest) => Promise<Uint32Array>) {
    if (this.hasNames(desc)) return true;
    const generation = this.namesVersion;
    const rows = Array.from(this.rows.values());
    const names = rows.map((row) => row.item.name);
    const dates = Float64Array.from(rows, (r) => r.item.created);
    const order = await sort({ names, dates, desc });
    if (this.namesVersion !== generation) return false;
    this.cache({ key: 'name', desc, rows: Array.from(order, (i) => rows[i]) });
    return true;
  }
  update(put: Asset[] = [], remove: string[] = []) {
    if (!put.length && !remove.length) return;
    const changes = new Map<Entry, Asset | undefined>();
    const deleted = new Set<Entry>();
    for (const item of put) {
      const existing = this.rows.get(item.id);
      if (existing) {
        const old = existing.item;
        if (!changes.has(existing)) changes.set(existing, old);
        if (old.name !== item.name || old.created !== item.created) this.namesVersion++;
        if (
          old.name !== item.name ||
          old.ext !== item.ext ||
          old.tags !== item.tags ||
          old.source !== item.source ||
          old.note !== item.note
        )
          existing.text = searchText(item);
        if (old.colors !== item.colors) existing.colors = undefined;
        existing.item = item;
      } else {
        const row = { item, text: searchText(item), seq: this.next++ };
        this.namesVersion++;
        this.rows.set(item.id, row);
        changes.set(row, undefined);
      }
    }
    for (const id of remove) {
      const row = this.rows.get(id);
      if (row) {
        deleted.add(row);
        changes.delete(row);
        this.rows.delete(id);
        this.namesVersion++;
      }
    }
    for (const view of this.views.values()) {
      const del = new Set(deleted),
        add: Entry[] = [];
      const cmp = compare(view.key);
      for (const [row, old] of changes) {
        if (!old || old.created !== row.item.created || cmp(old, row.item) !== 0) {
          if (old) del.add(row);
          add.push(row);
        }
      }
      if (del.size || add.length || changes.size > 10) view.active = undefined;
      if (view.active && changes.size) {
        const next = view.active.slice();
        for (const [row, old] of changes) {
          if (!old || Boolean(old.removed) !== Boolean(row.item.removed)) {
            view.active = undefined;
            break;
          }
          if (!old.removed) {
            const at = next.indexOf(old);
            if (at < 0) {
              view.active = undefined;
              break;
            }
            next[at] = row.item;
          }
        }
        if (view.active) view.active = next;
      }
      reinsert(view, add, del);
    }
  }
  query(filters: Filters, catalog: Catalog, order = defaultOrder, now = Date.now()): Asset[] {
    const { scope, ext, shape, rating, minWidth, minHeight, similar, tolerance, tags } = filters;
    const { wanted, excluded } = parseQuery(filters.text);
    const color = filters.color ? toLab(filters.color) : null;
    const folders = scope === 'folder' ? descendantIds(catalog.folders, filters.folder) : null;
    const seed = similar ? this.rows.get(similar) : undefined;
    const scores: number[] = [];
    const primary = seed ? colors(seed)[0] : null;
    const result: Asset[] = [];
    const sort = scope === 'trash' && order.key === 'created' ? 'removed' : order.key;
    const key = sort + order.desc;
    let view = this.views.get(key);
    if (!view) {
      view = { key: sort, desc: order.desc, rows: Array.from(this.rows.values()) };
      view.rows.sort(comparator(view));
    }
    this.cache(view);
    if (
      scope === 'all' &&
      !ext &&
      !shape &&
      !rating &&
      !minWidth &&
      !minHeight &&
      !color &&
      !seed &&
      !tags.length &&
      !wanted.length &&
      !excluded.length
    ) {
      if (view.active) return view.active;
      for (const row of view.rows) if (!row.item.removed) result.push(row.item);
      view.active = result;
      return result;
    }
    const since = now - 7 * 86400000;
    outer: for (const row of view.rows) {
      const a = row.item;
      if (!!a.removed !== (scope === 'trash')) continue;
      if (scope === 'starred' && !a.favorite) continue;
      if (scope === 'untagged' && a.tags.length) continue;
      if (scope === 'loose' && a.folders.length) continue;
      if (scope === 'recent' && a.created < since) continue;
      if (folders && !a.folders.some((id) => folders.has(id))) continue;
      if (
        ext &&
        (ext === 'video' ? !isVideo(a.ext) : ext === 'image' ? isVideo(a.ext) : a.ext !== ext)
      )
        continue;
      if (shape && !matchesShape(a, shape)) continue;
      if (a.rating < rating || a.width < minWidth || a.height < minHeight) continue;
      for (const tag of tags) if (!a.tags.includes(tag)) continue outer;
      for (const term of wanted) if (!row.text.includes(term)) continue outer;
      for (const term of excluded) if (row.text.includes(term)) continue outer;
      if (color && !nearColor(row, color, tolerance * tolerance)) continue;
      if (seed) {
        if (a.id === similar) continue;
        const weight = hamming(seed.item.fingerprint, a.fingerprint);
        if (scores.length === 100 && weight >= scores[99]) continue;
        const other = colors(row)[0];
        const chroma = primary && other ? Math.sqrt(distance(primary, other)) : 20;
        const score = weight + chroma * 0.4;
        if (scores.length === 100 && score >= scores[99]) continue;
        // The inspector needs at most 100 matches. Equal scores retain the current sort order.
        let lo = 0,
          hi = scores.length;
        while (lo < hi) {
          const mid = (lo + hi) >>> 1;
          if (scores[mid] <= score) lo = mid + 1;
          else hi = mid;
        }
        result.splice(lo, 0, a);
        scores.splice(lo, 0, score);
        if (result.length > 100) {
          result.pop();
          scores.pop();
        }
      } else result.push(a);
    }
    return result;
  }
}
