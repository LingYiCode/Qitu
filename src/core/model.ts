// SPDX-License-Identifier: AGPL-3.0-only
import { fieldLabels, validRule, type Rule, type SearchField } from './rules.ts';

export type Region = { x: number; y: number; width: number; height: number };
export type Mark = { id: string; text: string } & (
  | { kind: 'area'; region: Region }
  | { kind: 'time'; time: number }
);

export type Asset = {
  id: string;
  name: string;
  ext: string;
  width: number;
  height: number;
  size: number;
  created: number;
  modified: number;
  duration: number;
  colors: string[];
  fingerprint: string;
  rating: number;
  favorite: boolean;
  tags: string[];
  folders: string[];
  note: string;
  source: string;
  removed: number;
  marks?: Mark[];
};

export type ImportTarget = {
  path: string[];
  morePaths?: string[][];
  fields?: Pick<Asset, 'name' | 'rating' | 'tags' | 'note' | 'source'>;
};
export type Folder = { id: string; name: string; parent: string };
export type Scope = 'all' | 'recent' | 'starred' | 'loose' | 'untagged' | 'trash' | 'folder';
export type SortKey = 'created' | 'modified' | 'name' | 'size' | 'rating' | 'area';
export type Shape = '' | 'landscape' | 'portrait' | 'square' | 'wide';
export type Filters = {
  scope: Scope;
  folder: string;
  text: string;
  tags: string[];
  ext: string;
  shape: Shape;
  rating: number;
  minWidth: number;
  minHeight: number;
  color: string;
  tolerance: number;
  similar: string;
  field?: SearchField;
  tagMode?: 'any' | 'all' | 'exact';
  omitTags?: string[];
  direct?: boolean;
  rules?: Rule[];
  match?: 'all' | 'any';
};
export const emptyFilters: Filters = {
  scope: 'all',
  folder: '',
  text: '',
  tags: [],
  ext: '',
  shape: '',
  rating: 0,
  minWidth: 0,
  minHeight: 0,
  color: '',
  tolerance: 18,
  similar: '',
  field: 'all',
  tagMode: 'all',
  omitTags: [],
  direct: false,
  rules: [],
  match: 'all',
};
export type SmartFolder = { id: string; name: string; filters: Filters };
export type Catalog = {
  assets: Map<string, Asset>;
  folders: Folder[];
  smart: SmartFolder[];
};
export type Change = {
  put?: Asset[];
  remove?: string[];
  folders?: Folder[];
  smart?: SmartFolder[];
};

export const newCatalog = (): Catalog => ({ assets: new Map(), folders: [], smart: [] });
export function applyChange(catalog: Catalog, change: Change) {
  for (const asset of change.put ?? []) catalog.assets.set(asset.id, asset);
  for (const id of change.remove ?? []) catalog.assets.delete(id);
  if (change.folders) catalog.folders = change.folders;
  if (change.smart) catalog.smart = change.smart;
}
export const normalize = (text: string) => text.normalize('NFKC').toLowerCase().trim();
export function uniqueNames(names: string[]) {
  const result = new Map<string, string>();
  for (const name of names) {
    const key = normalize(name);
    if (key && !result.has(key)) result.set(key, name.trim());
  }
  return [...result.values()];
}
export const videoExtensions = ['mp4', 'webm', 'mov', 'm4v'];
export const imageExtensions = ['jpg', 'jpeg', 'png', 'webp', 'avif', 'gif', 'bmp', 'svg', 'ico'];
export const extensions = [...imageExtensions, ...videoExtensions];
export const isVideo = (ext: string) => videoExtensions.includes(ext);
export const extensionOf = (name: string) =>
  name.includes('.') ? name.split('.').at(-1)!.toLowerCase() : '';
export function baseName(name: string) {
  return name.replace(/\.[^.]+$/, '') || name;
}
export function formatBytes(bytes: number) {
  if (bytes < 1024) return bytes + ' B';
  const units = ['KB', 'MB', 'GB', 'TB'];
  let unit = 0;
  for (bytes /= 1024; bytes >= 1024 && unit < units.length - 1; bytes /= 1024) unit++;
  return bytes.toFixed(bytes >= 100 ? 0 : 1) + ' ' + units[unit];
}
export function formatDuration(seconds: number) {
  return Math.floor(seconds / 60) + ':' + String(Math.floor(seconds % 60)).padStart(2, '0');
}
export function safeName(name: string) {
  let clean = '',
    bytes = 0;
  // Leave space for extensions and duplicate counters on both NTFS and UTF-8 filesystems.
  for (const c of name.trim()) {
    const code = c.codePointAt(0)!;
    bytes += code < 128 ? 1 : code < 2048 ? 2 : code < 65536 ? 3 : 4;
    if (bytes > 220 || clean.length + c.length > 160) break;
    clean += code < 32 || /[\\/:*?"<>|]/.test(c) ? '_' : c;
  }
  clean = clean.replace(/[. ]+$/g, '');
  if (/^(?:con|nul|prn|aux|com[1-9¹²³]|lpt[1-9¹²³]) *(?:\.|$)/i.test(clean)) clean = '_' + clean;
  return clean || '未命名';
}
export function sourceLink(text: string) {
  try {
    const url = new URL(text);
    if (url.protocol === 'https:' || url.protocol === 'http:') return url.href;
  } catch {
    /* A note or incomplete URL is never an active link. */
  }
  return '';
}
export const newId = (): string => crypto.randomUUID();
export function descendantIds(folders: Folder[], id: string) {
  const children = new Map<string, string[]>();
  for (const f of folders) {
    if (!children.has(f.parent)) children.set(f.parent, []);
    children.get(f.parent)!.push(f.id);
  }
  const ids = new Set([id]);
  for (const parent of ids) for (const child of children.get(parent) ?? []) ids.add(child);
  return ids;
}
export function folderPath(folders: Folder[], id: string) {
  const parts: string[] = [];
  let f = folders.find((item) => item.id === id);
  while (f && parts.length < folders.length) {
    parts.unshift(f.name);
    const parent: string = f.parent;
    f = folders.find((item) => item.id === parent);
  }
  return parts.join(' / ');
}
export function createFolder(folders: Folder[], name: string, parent = ''): Folder {
  if (!name.trim() || name.trim().length > 120) throw new Error('文件夹名称须为 1 至 120 个字符');
  if (parent && !folders.some((f) => f.id === parent)) throw new Error('上级文件夹不存在');
  if (folders.some((f) => f.parent === parent && normalize(f.name) === normalize(name)))
    throw new Error('同一位置已有这个文件夹');
  return { id: newId(), name: name.trim(), parent };
}

// Treat library files as untrusted. Only a digest and a whitelisted extension reach a file path.
export function validId(value: unknown): value is string {
  return typeof value === 'string' && /^[0-9a-f]{64}$/.test(value);
}
const strings = (v: unknown): v is string[] =>
  Array.isArray(v) && v.every((x) => typeof x === 'string');
const number = (v: unknown) => typeof v === 'number' && Number.isFinite(v) && v >= 0;
const hex = (v: string) => /^#[0-9a-f]{6}$/i.test(v);
function validMark(mark: Mark, a: Asset) {
  if (
    !mark ||
    typeof mark.id !== 'string' ||
    !mark.id ||
    typeof mark.text !== 'string' ||
    !mark.text.trim()
  )
    return false;
  if (mark.kind === 'time')
    return isVideo(a.ext) && number(mark.time) && (!a.duration || mark.time <= a.duration + 0.01);
  if (mark.kind !== 'area' || !mark.region || isVideo(a.ext)) return false;
  const { x, y, width, height } = mark.region;
  return (
    [x, y, width, height].every(number) &&
    width > 0 &&
    height > 0 &&
    x + width <= 1.000001 &&
    y + height <= 1.000001
  );
}
function validAsset(a: Asset) {
  return (
    a &&
    validId(a.id) &&
    extensions.includes(a.ext) &&
    [a.name, a.note, a.source].every((x) => typeof x === 'string') &&
    [a.size, a.modified, a.created, a.removed, a.duration, a.rating, a.width, a.height].every(
      number,
    ) &&
    a.width > 0 &&
    a.height > 0 &&
    a.rating <= 5 &&
    Number.isInteger(a.rating) &&
    typeof a.favorite === 'boolean' &&
    strings(a.tags) &&
    strings(a.folders) &&
    strings(a.colors) &&
    (a.marks === undefined ||
      (Array.isArray(a.marks) &&
        a.marks.every((m) => validMark(m, a)) &&
        new Set(a.marks.map((m) => m.id)).size === a.marks.length)) &&
    a.colors.every(hex) &&
    /^[0-9a-f]{16}$/.test(a.fingerprint)
  );
}
function validFilters(f: Filters) {
  return (
    f &&
    ['all', 'recent', 'starred', 'loose', 'untagged', 'trash', 'folder'].includes(f.scope) &&
    [f.folder, f.text, f.ext, f.shape].every((x) => typeof x === 'string') &&
    strings(f.tags) &&
    (f.omitTags === undefined || strings(f.omitTags)) &&
    (f.field === undefined ||
      (typeof f.field === 'string' && Object.hasOwn(fieldLabels, f.field))) &&
    (f.direct === undefined || typeof f.direct === 'boolean') &&
    (f.tagMode === undefined || ['all', 'any', 'exact'].includes(f.tagMode)) &&
    (f.match === undefined || ['any', 'all'].includes(f.match)) &&
    (f.rules === undefined ||
      (Array.isArray(f.rules) && f.rules.length <= 20 && f.rules.every(validRule))) &&
    [f.rating, f.tolerance, f.minWidth, f.minHeight].every(number) &&
    (f.color === '' || hex(f.color)) &&
    (f.similar === '' || validId(f.similar))
  );
}
export function validateChange(change: Change) {
  const validFolder = (f: Folder | SmartFolder) =>
    f && typeof f.id === 'string' && f.id && typeof f.name === 'string';
  if (
    !change ||
    typeof change !== 'object' ||
    Array.isArray(change) ||
    (change.put !== undefined && (!Array.isArray(change.put) || !change.put.every(validAsset))) ||
    (change.remove !== undefined &&
      (!Array.isArray(change.remove) || !change.remove.every(validId))) ||
    (change.folders !== undefined &&
      (!Array.isArray(change.folders) ||
        !change.folders.every((f) => validFolder(f) && typeof f.parent === 'string'))) ||
    (change.smart !== undefined &&
      (!Array.isArray(change.smart) ||
        !change.smart.every((f) => validFolder(f) && validFilters(f.filters))))
  ) {
    throw new Error('素材库索引格式错误，请检查备份');
  }
  if (change.folders) {
    const parents = new Map(change.folders.map((f) => [f.id, f.parent]));
    if (parents.size !== change.folders.length) throw new Error('素材库中有重复文件夹');
    const checked = new Set<string>();
    for (const f of change.folders) {
      const path = new Set<string>();
      for (let id = f.id; id && !checked.has(id); id = parents.get(id)!) {
        if (path.has(id) || !parents.has(id)) throw new Error('素材库文件夹层级错误');
        path.add(id);
      }
      for (const id of path) checked.add(id);
    }
  }
}
