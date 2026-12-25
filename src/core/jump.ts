// SPDX-License-Identifier: AGPL-3.0-only
import Pinyin from 'tiny-pinyin';
import { normalize, type Catalog, type Scope } from './model.ts';
import type { Summary } from './search.ts';

type Type = 'folder' | 'smart' | 'tag' | 'scope';
export type Destination = {
  type: Type;
  id: string;
  label: string;
  parent?: string;
  count?: number;
};
export const destinationKey = (d: Destination) => d.type + ':' + d.id;
export function destinations(
  catalog: Catalog,
  summary: Summary,
  scopes: Record<Scope, string>,
  assign = false,
) {
  const rows: Destination[] = [];
  if (!assign) {
    for (const [id, label] of Object.entries(scopes))
      if (id !== 'folder') rows.push({ type: 'scope', label, id });
  }
  // Resolve the hierarchy once, including folders stored before their parents.
  const lookup = new Map(catalog.folders.map((f) => [f.id, f]));
  const paths = new Map<string, string>();
  for (const folder of catalog.folders) {
    let parent = folder.parent;
    const missing = [];
    while (parent && !paths.has(parent)) {
      const f = lookup.get(parent);
      if (!f || missing.length >= lookup.size) break;
      missing.push(f);
      parent = f.parent;
    }
    let prefix = paths.get(parent) ?? '';
    for (const f of missing.reverse()) {
      prefix = prefix ? prefix + ' / ' + f.name : f.name;
      paths.set(f.id, prefix);
    }
    rows.push({
      type: 'folder',
      label: folder.name,
      id: folder.id,
      parent: prefix,
      count: summary.folders.get(folder.id) ?? 0,
    });
  }
  if (!assign)
    for (const folder of catalog.smart)
      rows.push({ type: 'smart', label: folder.name, id: folder.id });
  for (const [tag, count] of summary.tags) rows.push({ type: 'tag', id: tag, label: tag, count });
  return rows;
}

const compact = (s: string) => normalize(s).replace(/\s+/g, '');
const han = /[\u3400-\u9fff]/;
const readings = new Map<string, string>();
function romanize(label: string) {
  let full = '',
    initials = '';
  for (const ch of label) {
    let p = ch;
    if (han.test(ch)) {
      p = readings.get(ch) ?? Pinyin.convertToPinyin(ch, '', true);
      readings.set(ch, p);
    }
    full += p;
    initials += p[0] ?? '';
  }
  return { full, initials };
}

function subsequence(text: string, q: string) {
  let first = -1;
  let at = -1;
  for (const ch of q) {
    at = text.indexOf(ch, at + 1);
    if (at < 0) return Infinity;
    if (first < 0) first = at;
  }
  return Math.min(199, at - first - q.length + 1 + first * 0.1);
}
function score(text: string, q: string) {
  if (text === q) return 0;
  if (text.startsWith(q)) return 5;
  const start = text.indexOf(q);
  if (start >= 0) return 15 + Math.min(10, start);
  return 60 + subsequence(text, q);
}

export function createJumpIndex(options: Destination[]) {
  const rows = options.map((item) => ({
    item,
    label: compact(item.label),
    parent: compact(item.parent ?? ''),
    pinyin: undefined as ReturnType<typeof romanize> | undefined,
  }));
  return (value: string, recent: string[] = [], limit = 60) => {
    const query = compact(value);
    const kind = query.startsWith('#') ? 'tag' : query.startsWith('/') ? 'folder' : '';
    const q = kind ? query.slice(1) : query;
    const latin = /[a-z]/.test(q) && Pinyin.isSupported();
    const matches: { item: Destination; rank: number }[] = [];
    for (const row of rows) {
      if (kind && row.item.type !== kind) continue;
      const recency = recent.indexOf(destinationKey(row.item));
      let rank = q ? score(row.label, q) : 0;
      if (latin && rank > 0 && han.test(row.label)) {
        const { full, initials } = (row.pinyin ??= romanize(row.label));
        rank = Math.min(rank, score(full, q) + 8, score(initials, q) + 9);
      }
      if (q && rank > 35 && row.parent) {
        const pos = (row.parent + '/' + row.label).indexOf(q);
        if (pos >= 0) rank = 35;
      }
      if (Number.isFinite(rank))
        matches.push({ item: row.item, rank: rank + (recency < 0 ? 1 : recency / 10) });
    }
    return matches
      .sort((a, b) => a.rank - b.rank)
      .slice(0, limit)
      .map((m) => m.item);
  };
}
