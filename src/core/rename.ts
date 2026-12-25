// SPDX-License-Identifier: AGPL-3.0-only
import { normalize, type Asset } from './model.ts';

export type RenameSpec =
  | { mode: 'format'; pattern: string; start: number }
  | { mode: 'replace'; find: string; replacement: string };

const digits = (n: number) => String(n).padStart(2, '0');
const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

function formatDate(created: number, token: string) {
  const d = new Date(created);
  const md = digits(d.getMonth() + 1) + '-' + digits(d.getDate());
  if (token === '%DD') return md;
  if (token === '%DDD')
    return months[d.getMonth()] + ' ' + digits(d.getDate()) + ', ' + d.getFullYear();
  return d.getFullYear() + '-' + md;
}

export function renameOne(item: Asset, spec: RenameSpec, index: number) {
  if (spec.mode === 'replace') {
    // A replacement like "$&" is literal user text.
    return spec.find && item.name.includes(spec.find)
      ? item.name.replaceAll(spec.find, () => spec.replacement).trim()
      : item.name;
  }
  return spec.pattern
    .replace(/%%|%N+|%D{1,3}|%T|[*＊]/g, (token) => {
      if (token === '%%') return '%';
      if (token === '%T') return item.tags.join('-');
      if (token[1] === 'N') return String(spec.start + index).padStart(token.length - 1, '0');
      if (token[1] === 'D') return formatDate(item.created, token);
      return item.name;
    })
    .trim();
}
export type RenamePlan = {
  changes: Map<string, { before: string; after: string }>;
  collisions: number;
  error?: string;
};

export async function renamePlan(
  items: Asset[],
  spec: RenameSpec,
  signal?: AbortSignal,
): Promise<RenamePlan> {
  const changes = new Map<string, { before: string; after: string }>();
  const seen = new Set<string>();
  let collisions = 0;
  const invalid = (error: string) => ({ changes, collisions, error });
  if (spec.mode === 'replace' && !spec.find) return invalid('请输入要查找的文字');
  if (spec.mode === 'format') {
    if (!spec.pattern.trim()) return invalid('请输入名称格式');
    if (!Number.isSafeInteger(spec.start) || spec.start < 0 || spec.start > 999999999)
      return invalid('请输入 0 到 999999999 之间的起始编号');
  }
  for (let i = 0; i < items.length; i++) {
    // Give the browser time to process more typing during large selections.
    if (i && i % 2048 === 0) await new Promise((resolve) => setTimeout(resolve, 0));
    signal?.throwIfAborted();
    const a = items[i];
    const name = renameOne(a, spec, i);
    if (name !== a.name) {
      if (!name || name.length > 240)
        return invalid('第 ' + (i + 1) + ' 项的名称须为 1 至 240 个字符');
      changes.set(a.id, { before: a.name, after: name });
    }
    const key = normalize(name) + '.' + a.ext;
    if (seen.has(key)) collisions++;
    seen.add(key);
  }
  return { changes, collisions };
}
