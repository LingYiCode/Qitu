// SPDX-License-Identifier: AGPL-3.0-only
import { createContext, useContext } from 'react';
import type { Asset, Filters, Folder, Mark } from '../core/model.ts';
import type { Summary } from '../core/search.ts';
import type { Library } from '../storage/library.ts';

export type StorageAction = 'disk' | 'demo' | 'browser' | 'copy' | 'return';
export type ModalRequest =
  | {
      type: 'text';
      title: string;
      value?: string;
      placeholder?: string;
      hint?: string;
      submit: (value: string) => unknown;
    }
  | { type: 'confirm'; title: string; body: string; action: string; submit: () => unknown }
  | { type: 'folder'; folder?: Folder; parent?: string; assign?: string[] }
  | { type: 'about' | 'keys' | 'library' | 'rules' | 'scan' }
  | { type: 'rename'; items: Asset[] }
  | { type: 'jump'; assign?: string[] }
  | { type: 'mark'; assetId: string; mark: Mark }
  | { type: 'errors'; messages: string[] };

export type Desk = {
  lib: Library;
  summary: Summary;
  revision: number;
  items: Asset[];
  filters: Filters;
  activeSmart: string;
  filter: (value: Partial<Filters>) => void;
  navigate: (next: Partial<Filters>, smart?: string) => void;
  selected: Asset[];
  ids: Set<string>;
  focus?: Asset;
  select: (ids: string[], focus?: string) => void;
  inspect: (open: boolean) => void;
  show: (request: ModalRequest | null) => void;
  toast: (message: string, undo?: boolean) => void;
  run: (task: Promise<unknown>, message?: string, undo?: boolean) => void;
  undo: () => void;
  compare?: () => void;
  preview: (item: Asset, mark?: Mark) => void;
  rename: (items: Asset[]) => void;
  favorite: (items: Asset[]) => void;
  trash: (items: Asset[]) => void;
  purge: (items: Asset[]) => void;
  tag: (items: Asset[]) => void;
  choose: (directory: boolean | 'eagle') => void;
  exportItems: (items: Asset[]) => void;
  storage: (action: StorageAction) => void;
  busy: boolean;
  dark: boolean;
  toggleTheme: () => void;
};
export const Context = createContext<Desk | null>(null);
export function useDesk() {
  const desk = useContext(Context);
  if (!desk) throw Error('Workspace unavailable');
  return desk;
}
export const idList = (items: Asset[]) => items.map((item) => item.id);
export const messageOf = (err: unknown) => (err instanceof Error ? err.message : String(err));
export const isEditable = (target: EventTarget | null) =>
  target instanceof HTMLElement &&
  !!target.closest('input, textarea, select, [contenteditable=true]');
export const nameOf = (kind: string) =>
  kind === 'disk'
    ? '本地文件夹'
    : kind === 'browser'
      ? '浏览器本地存储'
      : kind === 'demo'
        ? '示例 · 临时存储'
        : '临时存储';
export const scopes = {
  all: '全部素材',
  recent: '最近添加',
  starred: '我的收藏',
  loose: '未分类',
  untagged: '无标签',
  trash: '回收站',
  folder: '文件夹',
};
const dateFormat = new Intl.DateTimeFormat('zh-CN', {
  year: 'numeric',
  month: '2-digit',
  day: '2-digit',
});
export function formatDate(ms: number) {
  const date = new Date(ms);
  return Number.isNaN(date.getTime()) ? '未知日期' : dateFormat.format(date);
}
export const dragType = 'application/x-qitu-assets';
