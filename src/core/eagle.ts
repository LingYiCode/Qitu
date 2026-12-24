// SPDX-License-Identifier: AGPL-3.0-only
import { baseName, extensionOf, extensions, normalize, uniqueNames } from './model.ts';
import type { InputFile } from './import.ts';
import { eachLimit } from '../storage/store.ts';

type Info = Record<string, unknown>;
const object = (v: unknown): v is Info => !!v && typeof v === 'object' && !Array.isArray(v);
const text = (v: unknown) => (typeof v === 'string' ? v.trim() : '');
const list = (v: unknown) =>
  Array.isArray(v) ? v.filter((s): s is string => typeof s === 'string') : [];
const metadataName = (file: File) => file.name.toLowerCase() === 'metadata.json';

async function readInfo(file: File) {
  const value: unknown = JSON.parse((await file.text()).replace(/^\uFEFF/, ''));
  if (!object(value)) throw new Error('元数据格式无效');
  return value;
}
function folderPaths(nodes: unknown, root: string) {
  const paths = new Map<string, string[]>();
  const walk = (list: unknown, path: string[]) => {
    if (!Array.isArray(list)) return;
    if (path.length > 128) throw new Error('文件夹层级过深');
    for (const node of list) {
      if (!object(node) || !text(node.id) || !text(node.name)) continue;
      const child = [...path, text(node.name)];
      paths.set(text(node.id), child);
      walk(node.children, child);
    }
  };
  walk(nodes, [root]);
  return paths;
}

function original(files: File[], info: Info) {
  const ext = text(info.ext).toLowerCase().replace(/^\./, '');
  const same = (a: string, b: string) =>
    a === b || (['jpeg', 'jpg'].includes(a) && ['jpeg', 'jpg'].includes(b));
  if (ext && !extensions.includes(ext)) return;
  const candidates = files.filter((f) => {
    const suffix = extensionOf(f.name);
    return (
      extensions.includes(suffix) &&
      (!ext || same(suffix, ext)) &&
      !f.name.startsWith('.') &&
      !/^(?:thumbnail(?:[_-]|$))|(?:[_-]thumbnail)$/i.test(baseName(f.name))
    );
  });
  return (
    candidates.find((f) => normalize(baseName(f.name)) === normalize(text(info.name))) ??
    candidates.find((f) => f.size === info.size) ??
    candidates.sort((a, b) => b.size - a.size)[0]
  );
}

export function looksLikeEagle(inputs: InputFile[]) {
  return (
    inputs.some((i) => i.path.length === 1 && metadataName(i.file)) &&
    inputs.some(
      (i) =>
        i.path.length === 3 && i.path[1].toLowerCase() === 'images' && i.path[2].endsWith('.info'),
    )
  );
}

// This adapter receives read-only File objects. No handle to the Eagle directory is required.
export async function readEagle(
  inputs: InputFile[],
  signal: AbortSignal,
  onProgress: (done: number, total: number) => void,
) {
  const header = inputs.find((entry) => entry.path.length === 1 && metadataName(entry.file));
  if (!header) throw new Error('请选择包含 metadata.json 和 images 的 Eagle 资源库根目录');
  const metadata = await readInfo(header.file);
  const root = header.path[0];
  const label = (root.replace(/\.library$/i, '').trim() || '迁入') + ' (Eagle)';
  if (!Array.isArray(metadata.folders)) throw new Error('未识别到 Eagle 文件夹信息');
  const paths = folderPaths(metadata.folders, label);
  const groups = new Map<string, File[]>();
  for (const { file, path } of inputs) {
    if (
      path.length !== 3 ||
      path[0] !== root ||
      path[1].toLowerCase() !== 'images' ||
      !path[2].endsWith('.info')
    )
      continue;
    const id = path[2];
    if (!groups.has(id)) groups.set(id, []);
    groups.get(id)!.push(file);
  }
  if (!groups.size) throw new Error('此目录未找到 images/*.info 素材');
  const planned: (InputFile | undefined)[] = [];
  const errors: string[] = [];
  let ignored = 0,
    failed = 0,
    done = 0;
  onProgress(0, groups.size);
  await eachLimit([...groups], 8, async ([id, files], index) => {
    if (signal.aborted) return;
    try {
      const metadata = files.find(metadataName);
      if (!metadata) throw new Error('缺少 metadata.json');
      const info = await readInfo(metadata);
      if (info.isDeleted) {
        ignored++;
        return;
      }
      const file = original(files, info);
      if (!file) {
        ignored++;
        return;
      }
      const names = list(info.folders)
        .map((id) => paths.get(id))
        .filter((path): path is string[] => !!path);
      const rating = Number(info.star ?? info.rating);
      planned[index] = {
        file,
        path: names[0] ?? [label],
        morePaths: names.slice(1),
        fields: {
          name: text(info.name) || baseName(file.name),
          tags: uniqueNames(list(info.tags)),
          note: text(info.annotation) || text(info.note),
          source: text(info.url),
          rating: Number.isInteger(rating) && rating >= 1 && rating <= 5 ? rating : 0,
        },
      };
    } catch (err) {
      failed++;
      if (errors.length < 5)
        errors.push(id + ' · ' + (err instanceof Error ? err.message : '无法读取元数据'));
    } finally {
      done++;
      if (done % 32 === 0 || done === groups.size) onProgress(done, groups.size);
    }
  });
  return { files: planned.filter((e): e is InputFile => !!e), ignored, failed, errors };
}
