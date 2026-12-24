// SPDX-License-Identifier: AGPL-3.0-only
import {
  descendantIds,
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
export function summarize(catalog: Catalog, now = Date.now()): Summary {
  const parents = new Map(catalog.folders.map((f) => [f.id, f.parent]));
  const summary: Summary = {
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
  };
  const plus = (map: Map<string, number>, key: string) => map.set(key, (map.get(key) ?? 0) + 1);
  const seen = new Set<string>();
  for (const item of catalog.assets.values()) {
    summary.size += item.size;
    if (item.removed) {
      summary.trash++;
      continue;
    }
    summary.total++;
    if (item.created >= now - 7 * 86400000) summary.recent++;
    if (item.favorite) summary.starred++;
    if (!item.folders.length) summary.loose++;
    if (!item.tags.length) summary.untagged++;
    plus(summary.formats, item.ext);
    for (const tag of item.tags) plus(summary.tags, tag);
    if (!item.folders.length) continue;
    seen.clear();
    for (const folder of item.folders) {
      let id = folder;
      while (id && !seen.has(id)) {
        seen.add(id);
        plus(summary.folders, id);
        id = parents.get(id) ?? '';
      }
    }
  }
  return summary;
}
type Entry = { item: Asset; text: string; colors?: ReturnType<typeof toLab>[] };
const entry = (item: Asset): Entry => ({
  item,
  text: normalize([item.name + '.' + item.ext, ...item.tags, item.note, item.source].join('\n')),
});
function compare(key: SortKey) {
  if (key === 'name') return (a: Asset, b: Asset) => collator.compare(a.name, b.name);
  if (key === 'area') return (a: Asset, b: Asset) => a.width * a.height - b.width * b.height;
  return (a: Asset, b: Asset) => a[key] - b[key];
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

// Keep one sorted view. Search keystrokes reuse it and only inspect normalized strings.
export class SearchIndex {
  private rows = new Map<string, Entry>();
  private sorted: Entry[] | undefined;
  private sortKey = '';
  constructor(items: Iterable<Asset>) {
    for (const item of items) this.rows.set(item.id, entry(item));
  }
  update(put: Asset[] = [], remove: string[] = []) {
    for (const item of put) this.rows.set(item.id, entry(item));
    for (const id of remove) this.rows.delete(id);
    if (put.length || remove.length) this.sorted = undefined;
  }
  query(filters: Filters, catalog: Catalog, order = defaultOrder, now = Date.now()): Asset[] {
    const { scope, ext, shape, rating, minWidth, minHeight, similar, tolerance, tags } = filters;
    const { wanted, excluded } = parseQuery(filters.text);
    const color = filters.color ? toLab(filters.color) : null;
    const folders = scope === 'folder' ? descendantIds(catalog.folders, filters.folder) : null;
    const seed = similar ? this.rows.get(similar) : undefined;
    const score = new Map<string, number>();
    const result: Asset[] = [];
    const sort = scope === 'trash' && order.key === 'created' ? 'removed' : order.key;
    const key = sort + order.desc;
    if (!this.sorted || this.sortKey !== key) {
      const cmp =
        sort === 'removed' ? (a: Asset, b: Asset) => a.removed - b.removed : compare(sort);
      const sign = order.desc ? -1 : 1;
      this.sorted = Array.from(this.rows.values()).sort(
        (a, b) => sign * cmp(a.item, b.item) || b.item.created - a.item.created,
      );
      this.sortKey = key;
    }
    const since = now - 7 * 86400000;
    outer: for (const row of this.sorted) {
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
      if (color && !colors(row).some((p) => distance(color, p) <= tolerance * tolerance)) continue;
      if (seed) {
        if (a.id === similar) continue;
        const first = colors(seed)[0],
          other = colors(row)[0];
        const chroma = first && other ? Math.sqrt(distance(first, other)) : 20;
        score.set(a.id, hamming(seed.item.fingerprint, a.fingerprint) + chroma * 0.4);
      }
      result.push(a);
    }
    if (seed) {
      result.sort((a, b) => score.get(a.id)! - score.get(b.id)!);
      return result.slice(0, 100);
    }
    return result;
  }
}
