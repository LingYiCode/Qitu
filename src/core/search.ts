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
import { toLab } from './color.ts';
import { ColorIndex, nearColor, VisualIndex } from './visual.ts';
import { compileQuery } from './query.ts';
import { compileRules, type SearchField } from './rules.ts';
export { parseQuery } from './query.ts';

export type Order = { key: SortKey; desc: boolean };
export const defaultOrder: Order = { key: 'created', desc: true };
const collator = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' });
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
      // Metadata edits retain the original tag and folder arrays. Avoid walking
      // every tag and ancestor twice when only the favorite count can change.
      if (
        old &&
        old.tags === item.tags &&
        old.folders === item.folders &&
        old.removed === item.removed &&
        old.created === item.created &&
        old.size === item.size &&
        old.ext === item.ext
      ) {
        if (!item.removed && old.favorite !== item.favorite)
          this.value.starred += item.favorite ? 1 : -1;
        continue;
      }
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
type Entry = {
  item: Asset;
  text: string;
  seq: number;
  field?: SearchField;
  part?: string;
};
type Sorted = {
  key: Key;
  desc: boolean;
  rows: Entry[];
  active?: Asset[];
  last?: { term: string; field: SearchField; ordinals: number[] };
};
// Bound the active sort's hints, visual ranking and palette cache. At most
// 13 + 33 + 2 + 6 × 24 bytes per row, or about 48 MiB of packed data.
const batch = 1024;
const maxWarmRows = 262144;
const removed = 8,
  favorite = 16,
  untagged = 32,
  loose = 64;
function bit(n: number) {
  return 1 << (Math.imul(n, 0x9e3779b1) >>> 27);
}
// Character and pair signatures can only rule out impossible matches. A
// candidate still needs a real substring check, including for hash collisions.
function textBits(text: string) {
  let chars = 0,
    pairs = 0,
    previous = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    chars |= bit(c);
    if (i) pairs |= bit((previous << 16) | c);
    previous = c;
  }
  return [chars, pairs];
}
function matchTags(stored: number, selected: number, any: boolean) {
  return any ? (stored & selected) !== 0 : (stored & selected) === selected;
}
class Hints {
  readonly rows: Entry[];
  readonly chars: Uint32Array;
  readonly pairs: Uint32Array;
  readonly tags: Uint32Array;
  readonly states: Uint8Array;
  private packed = 0;
  // Tags in the first 32 slots have exact membership bits. Unindexed tags
  // are checked against original strings. No dictionary grows with the library.
  private slots = new Map<string, number>();
  mask(tags: string[]) {
    let bits = 0;
    for (const tag of tags) {
      const value = this.slots.get(tag);
      if (!value) return 0;
      bits |= value;
    }
    return bits;
  }
  constructor(rows: Entry[]) {
    this.rows = rows;
    this.chars = new Uint32Array(rows.length);
    this.pairs = new Uint32Array(rows.length);
    this.tags = new Uint32Array(rows.length);
    this.states = new Uint8Array(rows.length);
  }
  get ready() {
    return this.packed === this.rows.length;
  }
  write(i: number) {
    const { text, item } = this.rows[i];
    // Saturate the signature for long notes and URLs to bound idle work.
    const [chars, pairs] = text.length > 256 ? [-1, -1] : textBits(text);
    this.chars[i] = chars;
    this.pairs[i] = pairs;
    let bits = 0;
    for (const tag of item.tags) {
      let value = this.slots.get(tag);
      if (!value && this.slots.size < 32) {
        value = 1 << this.slots.size;
        this.slots.set(tag, value);
      }
      bits |= value ?? 0;
    }
    this.tags[i] = bits;
    this.states[i] =
      item.rating |
      (item.removed ? removed : 0) |
      (item.favorite ? favorite : 0) |
      (item.tags.length ? 0 : untagged) |
      (item.folders.length ? 0 : loose);
  }
  fill() {
    const end = Math.min(this.packed + batch, this.rows.length);
    for (let i = this.packed; i < end; i++) this.write(i);
    this.packed = end;
  }
}

const searchText = (item: Asset) => {
  const fields = [item.name + '.' + item.ext, ...item.tags, item.note, item.source];
  if (item.marks) for (const m of item.marks) fields.push(m.text);
  return normalize(fields.join('\n'));
};
function fieldText(row: Entry, field: SearchField) {
  if (field === 'all') return row.text;
  if (row.field === field) return row.part!;
  const a = row.item;
  const value =
    field === 'name'
      ? a.name + '.' + a.ext
      : field === 'tags'
        ? a.tags.join('\n')
        : field === 'marks'
          ? (a.marks?.map((m) => m.text).join('\n') ?? '')
          : a[field];
  row.field = field;
  return (row.part = normalize(value));
}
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
  private visual?: VisualIndex;
  private palette?: ColorIndex;
  private hints?: Hints;
  private kernel?: WebAssembly.Module | null;
  constructor(items: Iterable<Asset>, module?: WebAssembly.Module | null) {
    this.kernel = module;
    for (const item of items)
      this.rows.set(item.id, { item, text: searchText(item), seq: this.next++ });
  }
  private cache(view: Sorted) {
    const key = view.key + view.desc;
    this.views.delete(key);
    this.views.set(key, view);
    if (this.views.size > 4) {
      const oldest = this.views.keys().next().value!;
      if (this.visual?.rows === this.views.get(oldest)?.rows) this.visual = undefined;
      if (this.palette?.rows === this.views.get(oldest)?.rows) this.palette = undefined;
      if (this.hints?.rows === this.views.get(oldest)?.rows) this.hints = undefined;
      this.views.delete(oldest);
    }
    return view;
  }
  // Do not construct uncached sorts or delay the initial gallery render.
  get canWarm() {
    return this.rows.size >= 4096 && this.rows.size <= maxWarmRows;
  }
  warm(order: Order = defaultOrder) {
    const view = this.views.get(order.key + order.desc);
    if (!view || !this.canWarm) return true;
    if (this.hints?.rows !== view.rows) this.hints = new Hints(view.rows);
    if (!this.hints.ready) {
      this.hints.fill();
      return false;
    }
    if (this.visual?.rows !== view.rows) this.visual = new VisualIndex(view.rows, this.kernel);
    if (!this.visual.fill(batch)) return false;
    if (this.palette?.rows !== view.rows) this.palette = new ColorIndex(view.rows);
    return this.palette.warm(this.visual);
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
    let recolored = false,
      visualChange = false;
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
          old.note !== item.note ||
          old.marks !== item.marks
        ) {
          existing.text = searchText(item);
          existing.field = undefined;
          existing.part = undefined;
        }
        if (
          old.colors !== item.colors ||
          old.fingerprint !== item.fingerprint ||
          old.removed !== item.removed
        )
          visualChange = true;
        if (old.colors !== item.colors) recolored = true;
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
      view.last = undefined;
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
      const reordered = del.size || add.length;
      const hints = this.hints?.rows === view.rows ? this.hints : undefined;
      const palette = this.palette?.rows === view.rows ? this.palette : undefined;
      const visual = this.visual?.rows === view.rows ? this.visual : undefined;
      if (reordered || changes.size > 8) {
        if (hints) this.hints = undefined;
        if (palette && (reordered || recolored)) this.palette = undefined;
        if (visual && (reordered || visualChange)) this.visual = undefined;
      } else if (hints || (palette && recolored) || (visual && visualChange)) {
        for (const [row, old] of changes) {
          const i = view.rows.indexOf(row);
          hints?.write(i);
          if (old?.colors !== row.item.colors) palette?.invalidate(i);
          if (visualChange) visual?.write(i);
        }
      }
      reinsert(view, add, del);
    }
  }
  query(filters: Filters, catalog: Catalog, order = defaultOrder, now = Date.now()): Asset[] {
    const { scope, ext, shape, rating, minWidth, minHeight, similar, tolerance, tags } = filters;
    const { test, literal } = compileQuery(filters.text);
    const { field = 'all', tagMode = 'all', omitTags = [] } = filters;
    const conditions = compileRules(filters, now);
    const color = filters.color ? toLab(filters.color) : null;
    const folders =
      scope === 'folder'
        ? filters.direct
          ? new Set([filters.folder])
          : descendantIds(catalog.folders, filters.folder)
        : null;
    const seed = similar ? this.rows.get(similar) : undefined;
    const result: Asset[] = [];
    const sort = scope === 'trash' && order.key === 'created' ? 'removed' : order.key;
    const key = sort + order.desc;
    let view = this.views.get(key);
    if (!view) {
      view = { key: sort, desc: order.desc, rows: Array.from(this.rows.values()) };
      view.rows.sort(comparator(view));
    }
    this.cache(view);
    if (seed && this.visual?.rows !== view.rows)
      this.visual = new VisualIndex(view.rows, this.kernel);
    const ranking = seed ? this.visual : undefined;
    const hints = this.hints?.rows === view.rows && this.hints.ready ? this.hints : undefined;
    const simple =
      scope === 'all' &&
      !ext &&
      !shape &&
      !rating &&
      !minWidth &&
      !minHeight &&
      !tags.length &&
      !omitTags.length &&
      !conditions;
    const plain = simple && !color;
    if (plain && seed && !test) return ranking!.nearest(seed);
    if (plain && !seed && (!test || literal)) {
      if (literal) {
        // Extending a single keyword can only narrow its previous result.
        const prior = view.last;
        const previous =
          prior && field === prior.field && literal.startsWith(prior.term) ? prior.ordinals : null;
        const ordinals: number[] = [];
        const rows = view.rows;
        const [chars, pairs] = hints ? textBits(literal.slice(0, 16)) : [0, 0];
        const end = previous ? previous.length : rows.length;
        for (let at = 0; at < end; at++) {
          const i = previous ? previous[at] : at;
          if (
            hints &&
            ((hints.chars[i] & chars) !== chars ||
              (hints.pairs[i] & pairs) !== pairs ||
              hints.states[i] & removed)
          )
            continue;
          const row = rows[i];
          const value = field === 'all' ? row.text : fieldText(row, field);
          if (value.includes(literal) && (hints || !row.item.removed)) {
            result.push(row.item);
            ordinals.push(i);
          }
        }
        view.last = { term: literal, field, ordinals };
        return result;
      }
      if (view.active) return view.active;
      for (const row of view.rows) if (!row.item.removed) result.push(row.item);
      view.active = result;
      return result;
    }
    const populate = simple && !test && !seed;
    if (color && populate && view.rows.length <= maxWarmRows && this.palette?.rows !== view.rows)
      this.palette = new ColorIndex(view.rows);
    const palette = this.palette?.rows === view.rows ? this.palette : undefined;
    const threshold = tolerance * tolerance;
    const testColor = color
      ? (i: number) =>
          palette
            ? palette.matches(i, color, threshold, populate)
            : nearColor(view.rows[i].item.colors, color, threshold)
      : undefined;
    const since = now - 7 * 86400000;
    ranking?.beginFilter();
    const bits = hints && tags.length ? hints.mask(tags) : 0;
    const required =
      scope === 'trash'
        ? removed
        : scope === 'starred'
          ? favorite
          : scope === 'untagged'
            ? untagged
            : scope === 'loose'
              ? loose
              : 0;
    const stateMask = required | removed;
    const shortcut =
      hints &&
      !seed &&
      !test &&
      !ext &&
      !shape &&
      !minHeight &&
      !minWidth &&
      !conditions &&
      (!tags.length || (bits && tagMode !== 'exact')) &&
      !omitTags.length &&
      scope !== 'recent' &&
      !folders;
    if (shortcut) {
      for (let i = 0; i < hints.states.length; i++) {
        const state = hints.states[i];
        if ((state & stateMask) !== required || (state & 7) < rating) continue;
        if (bits && !matchTags(hints.tags[i], bits, tagMode === 'any')) continue;
        if (testColor && !testColor(i)) continue;
        result.push(view.rows[i].item);
      }
      return result;
    }
    outer: for (let i = 0; i < view.rows.length; i++) {
      if (
        hints &&
        bits &&
        ((hints.states[i] & 7) < rating || !matchTags(hints.tags[i], bits, tagMode === 'any'))
      )
        continue;
      const row = view.rows[i];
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
      if (bits) {
        if (tagMode === 'exact' && a.tags.length !== tags.length) continue;
      } else if (tags.length) {
        if (tagMode === 'any') {
          let found = false;
          for (const tag of tags)
            if (a.tags.includes(tag)) {
              found = true;
              break;
            }
          if (!found) continue;
        } else {
          if (tagMode === 'exact' && a.tags.length !== tags.length) continue;
          for (const tag of tags) if (!a.tags.includes(tag)) continue outer;
        }
      }
      for (const tag of omitTags) if (a.tags.includes(tag)) continue outer;
      if (test && !test(fieldText(row, field))) continue;
      if (conditions && !conditions(a)) continue;
      if (testColor && !testColor(i)) continue;
      if (ranking) ranking.flags[i] |= 2;
      else result.push(a);
    }
    return seed ? ranking!.nearest(seed, true) : result;
  }
}
