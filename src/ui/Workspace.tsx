// SPDX-License-Identifier: AGPL-3.0-only
import {
  memo,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ChangeEvent,
  type DragEvent,
  type ReactNode,
} from 'react';
import {
  CheckCircle2,
  ChevronRight,
  FolderOpen,
  ImagePlus,
  LoaderCircle,
  Minus,
  Plus,
  Undo2,
  X,
} from 'lucide-react';
import {
  emptyFilters,
  extensions,
  isVideo,
  formatBytes,
  type Asset,
  type Mark,
  type Filters,
  type Folder,
} from '../core/model.ts';
import { defaultOrder, type Order } from '../core/search.ts';
import type { View } from '../core/layout.ts';
import { looksLikeEagle, readEagle } from '../core/eagle.ts';
import { fromDrop, fromFiles, importFiles, type InputFile, type Progress } from '../core/import.ts';
import type { Library } from '../storage/library.ts';
import { exportOriginals } from '../storage/export.ts';
import {
  Context,
  dragType,
  idList,
  isEditable,
  messageOf,
  type Desk,
  type ModalRequest,
  type StorageAction,
} from './desk.ts';
import { useOrder } from './useOrder.ts';
import { useWarmSearch } from './useWarmSearch.ts';
import { clearUrls } from './media.tsx';
import { IconButton } from './common.tsx';
import { Sidebar } from './Sidebar.tsx';
import { Toolbar, Heading, FilterChips } from './Toolbar.tsx';
import { Gallery, type GalleryControl } from './Gallery.tsx';
import { Inspector } from './Inspector.tsx';
import { Compare } from './Compare.tsx';
import { Preview } from './Preview.tsx';
import { Dialogs } from './Dialogs.tsx';

type Props = {
  lib: Library;
  switching: boolean;
  storage: (action: StorageAction | 'resume') => void;
  recent?: string;
  dismissRecent: () => void;
};
type Place = { filters: Filters; smart: string };
type Notice = { message: string; undo?: boolean };
type Destination = { folder?: Folder; tag?: string };
function usePreference<T>(
  key: string,
  initial: T,
  valid: (value: T) => boolean = (val) => typeof val === typeof initial,
) {
  const name = 'qitu.' + key;
  const [value, setValue] = useState<T>(() => {
    try {
      const raw = localStorage.getItem(name);
      if (raw !== null) {
        const parsed = JSON.parse(raw);
        if (valid(parsed)) return parsed;
      }
    } catch {
      /* Storage is optional for preferences. */
    }
    return initial;
  });
  useEffect(() => {
    try {
      localStorage.setItem(name, JSON.stringify(value));
    } catch {
      /* Session only. */
    }
  }, [name, value]);
  return [value, setValue] as const;
}
// A modal preview makes the library behind it inert. Keep its mounted
// virtual window, controls and scroll position until the preview closes.
const LibrarySurface = memo(
  function LibrarySurface({
    desk,
    children,
  }: {
    desk: Desk;
    covered: boolean;
    children: ReactNode;
  }) {
    return <Context.Provider value={desk}>{children}</Context.Provider>;
  },
  (before, after) => before.covered && after.covered && before.desk.lib === after.desk.lib,
);

function StorageStatus({ lib, open }: { lib: Library; open: () => void }) {
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    let timer: number;
    const stop = lib.watchSaving((pending) => {
      if (pending) timer = window.setTimeout(() => setSaving(true), 180);
      else {
        clearTimeout(timer);
        setSaving(false);
      }
    });
    return () => {
      clearTimeout(timer);
      stop();
    };
  }, [lib]);
  const status = saving ? '正在保存…' : '';
  return (
    <>
      <button
        className={'storage-status' + (saving ? ' saving' : '')}
        onClick={open}
        title="管理素材库"
      >
        {saving ? (
          <>
            <LoaderCircle size={14} className="spinning" />
            {status}
          </>
        ) : (
          <>
            {lib.store.kind === 'disk' ? <FolderOpen size={14} /> : <CheckCircle2 size={14} />}
            <span>{lib.store.name}</span>
            <span> · {formatBytes(lib.summary.size)}</span>
          </>
        )}
      </button>
      <span className="sr-only" role="status">
        {status}
      </span>
    </>
  );
}

export function Workspace({
  lib,
  storage: changeStorage,
  recent,
  switching,
  dismissRecent,
}: Props) {
  const revision = useSyncExternalStore(lib.subscribe, lib.snapshot, lib.snapshot);
  const summary = lib.summary;
  const [history, setHistory] = useState<{ places: Place[]; at: number }>({
    places: [{ filters: emptyFilters, smart: '' }],
    at: 0,
  });
  const place = history.places[history.at];
  const filters = place.filters;
  const deferred = useDeferredValue(filters);
  const [order, setOrder] = usePreference<Order>(
    'order',
    defaultOrder,
    (v) =>
      ['created', 'modified', 'rating', 'size', 'area', 'name'].includes(v.key) &&
      typeof v.desc === 'boolean',
  );
  const { effective, sorting } = useOrder(lib.index, lib.catalog.assets.size, order);
  const items = useMemo(
    () => lib.index.query(deferred, lib.catalog, effective),
    [lib, deferred, revision, effective],
  );
  const [view, setView] = usePreference<View>('view', 'grid', (v) =>
    ['grid', 'justified', 'masonry', 'list'].includes(v),
  );
  const [labels, setLabels] = usePreference('labels', true);
  const [size, setSize] = usePreference(
    'tileSize',
    190,
    (n) => typeof n === 'number' && n >= 110 && n <= 360,
  );
  const [dark, setDark] = usePreference('dark', false);
  const [width, setWidth] = useState(() => window.innerWidth);
  const narrow = width < 880;
  const [leftPanel, setSidebar] = useState(() => !narrow);
  const [focusMode, setFocusMode] = useState(false);
  const sidebar = leftPanel && !focusMode;
  const [details, setDetails] = usePreference('inspector', true);
  const [showEmptyDetails, setShowEmptyDetails] = useState(false);
  const [selection, setSelection] = useState<{ ids: Set<string>; focus: string }>({
    ids: new Set(),
    focus: '',
  });
  const selected = useMemo(
    () => Array.from(selection.ids, (id) => lib.get(id)).filter((a): a is Asset => !!a),
    [selection, lib, revision],
  );
  const counts =
    (selected.length ? selected.length.toLocaleString() + ' / ' : '') +
    items.length.toLocaleString();
  const countLabel =
    (sorting ? '正在按名称排序…　' : '') + (selected.length ? '已选 ' : '') + counts + ' 项素材';
  const compactCount = (width <= 460 && selected.length > 0) || (width <= 680 && sorting);
  const focus = lib.get(selection.focus) ?? selected[0];
  const [previewMark, setPreviewMark] = useState<Mark>();
  const [previewId, setPreviewId] = useState('');
  const [comparing, setComparing] = useState(false);
  const compare =
    selected.length === 2 && selected.every((a) => !isVideo(a.ext))
      ? () => setComparing(true)
      : undefined;
  const previewItem = previewId ? lib.get(previewId) : undefined;
  const previewIndex = previewItem ? items.indexOf(previewItem) : -1;
  const previewing = previewIndex >= 0;
  const [modal, show] = useState<ModalRequest | null>(null);
  const [notice, setNotice] = useState<Notice>();
  const [progress, setProgress] = useState<Progress>();
  const [migration, setMigration] = useState('');
  const [scanning, setScanning] = useState<number>();
  const [exporting, setExporting] = useState<{ done: number; total: number }>();
  const [dragging, setDragging] = useState<Destination>();
  const drags = useRef(0);
  const job = useRef<AbortController | null>(null);
  const lastFocus = useRef<HTMLElement | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const filesRef = useRef<HTMLInputElement>(null);
  const dirRef = useRef<HTMLInputElement>(null);
  const eagleRef = useRef<HTMLInputElement>(null);
  const gallery = useRef<GalleryControl>(null);
  const wasPreviewing = useRef(false);
  useLayoutEffect(() => {
    // On return the gallery ref reflects the latest query, dimensions and edits.
    if (wasPreviewing.current && !previewing && focus)
      gallery.current?.scrollTo(items.indexOf(focus));
    wasPreviewing.current = previewing;
  }, [previewing, items, focus]);
  const busy = !!progress || scanning !== undefined || !!migration || !!exporting;
  useWarmSearch(lib.index, effective, revision, !busy && !sorting && deferred.scope !== 'trash');
  const right = !focusMode && details && (showEmptyDetails || (!narrow && items.length > 0));
  const noticeTimer = useRef(0);
  function toast(message: string, undo = false) {
    setNotice({ message, undo });
    clearTimeout(noticeTimer.current);
    noticeTimer.current = window.setTimeout(() => setNotice(undefined), undo ? 5000 : 3500);
  }
  function run(task: Promise<unknown>, message?: string, undo = false) {
    void task
      .then(() => {
        if (message) toast(message, undo);
      })
      .catch((err) => {
        toast('操作失败，' + (messageOf(err) || '请检查素材库权限和剩余空间'));
      });
  }
  function undo() {
    run(lib.undo().then((label) => toast(label ? '已撤销「' + label + '」' : '没有可撤销的编辑')));
  }
  function select(ids: string[], primary?: string) {
    setComparing(false);
    setSelection({ ids: new Set(ids), focus: primary ?? ids.at(-1) ?? '' });
    if (!ids.length) setShowEmptyDetails(false);
  }
  function inspect(show: boolean) {
    setFocusMode(false);
    setDetails(show);
    setShowEmptyDetails(show);
  }
  function reset() {
    select([]);
    setPreviewId('');
    if (narrow) setSidebar(false);
  }
  function filter(patch: Partial<Filters>) {
    reset();
    setHistory((current) => {
      const places = [...current.places];
      places[current.at] = { filters: { ...places[current.at].filters, ...patch }, smart: '' };
      return { ...current, places };
    });
  }
  function navigate(next: Partial<Filters>, smart = '') {
    reset();
    setHistory((current) => {
      const places = current.places.slice(0, current.at + 1).slice(-49);
      places.push({ filters: { ...emptyFilters, ...next }, smart });
      return { places, at: places.length - 1 };
    });
  }
  function travel(step: number) {
    reset();
    setHistory((current) => ({
      ...current,
      at: Math.min(current.places.length - 1, Math.max(0, current.at + step)),
    }));
  }
  function storage(action: StorageAction | 'resume') {
    if (busy || job.current) {
      toast('请等文件处理完成后再切换素材库');
      return;
    }
    changeStorage(action);
  }
  useLayoutEffect(() => {
    // The original workspace survives canceled pickers and failed copies.
    if (!switching && document.activeElement === document.body)
      lastFocus.current?.focus({ preventScroll: true });
  }, [switching]);
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  }, [dark]);
  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth);
    window.addEventListener('resize', onResize);
    dirRef.current?.setAttribute('webkitdirectory', '');
    eagleRef.current?.setAttribute('webkitdirectory', '');
    return () => {
      window.removeEventListener('resize', onResize);
      clearTimeout(noticeTimer.current);
      clearUrls(lib);
    };
  }, [lib]);
  useEffect(() => {
    if (narrow) setSidebar(false);
    else setSidebar(true);
  }, [narrow]);
  useEffect(() => {
    if (filters.scope === 'folder' && !lib.catalog.folders.some((f) => f.id === filters.folder))
      navigate({});
    if (filters.similar && !lib.get(filters.similar)) navigate({});
  }, [filters, lib, revision]);
  useEffect(() => {
    if (!selection.ids.size) return;
    const visible =
      selection.ids.size <= 8
        ? selected.filter((a) => items.includes(a))
        : items.filter((a) => selection.ids.has(a.id));
    if (visible.length !== selection.ids.size)
      select(
        idList(visible),
        visible.some((a) => a.id === selection.focus) ? selection.focus : undefined,
      );
    if (previewId && !visible.some((a) => a.id === previewId)) setPreviewId('');
  }, [items]);
  useEffect(() => {
    if (lib.warnings) toast('更改已保存，有旧文件未能清理。请检查文件夹写入权限。');
  }, [lib.warnings]);

  function favorite(list: Asset[]) {
    const next = !list.every((a) => a.favorite);
    run(
      lib.edit(idList(list), '修改收藏', () => ({ favorite: next })),
      next ? '已加入收藏' : '已取消收藏',
      true,
    );
  }
  function rename(list: Asset[]) {
    if (list.length > 1) {
      show({ type: 'rename', items: list });
      return;
    }
    show({
      type: 'text',
      title: '重命名',
      value: list[0].name,
      placeholder: '素材名称',
      submit: (name) => lib.edit(idList(list), '重命名', () => ({ name })),
    });
  }
  function tag(list: Asset[]) {
    show({
      type: 'text',
      title: '添加标签',
      placeholder: '输入标签，以逗号分隔',
      submit: (value) => lib.tag(idList(list), value.split(/[,，]/)),
    });
  }
  function trash(list: Asset[]) {
    const remove = !list[0].removed;
    const nextIndex = items.findIndex((a) => a.id === list[0].id);
    const next = items[nextIndex + 1] ?? items[nextIndex - 1];
    run(
      lib.trash(idList(list), remove).then(() => {
        if (previewId && next) {
          select([next.id]);
          setPreviewId(next.id);
        } else {
          select([]);
          setPreviewId('');
        }
      }),
      list.length + ' 项已' + (remove ? '移入回收站' : '恢复'),
      true,
    );
  }
  function purge(list: Asset[]) {
    show({
      type: 'confirm',
      title: '彻底删除 ' + list.length + ' 项素材？',
      body: '将从当前素材库中永久删除这些原图、缩略图和记录。导入前的外部源文件不受影响。此操作无法撤销。',
      action: '彻底删除',
      submit: async () => {
        await lib.purge(idList(list));
        select([]);
      },
    });
  }
  function preview(item: Asset, mark?: Mark) {
    setPreviewMark(mark);
    select([item.id]);
    setPreviewId(item.id);
  }
  function firstResult(openPreview: boolean) {
    // A keypress can arrive before React finishes painting a deferred query.
    const current = filters === deferred ? items : lib.index.query(filters, lib.catalog, effective);
    if (!current.length) return;
    searchRef.current?.blur();
    if (openPreview) preview(current[0]);
    else select([current[0].id]);
    gallery.current?.scrollTo(0);
  }
  function move(index: number) {
    const item = items[index];
    if (!item) return;
    select([item.id]);
    if (previewId) setPreviewId(item.id);
    else gallery.current?.scrollTo(index);
  }
  function choose(directory: boolean | 'eagle') {
    if (lib.store.kind === 'demo') {
      toast('请先返回自己的素材库，再导入个人文件');
      return;
    }
    if (busy) {
      toast('正在处理文件，请稍候');
      return;
    }
    (directory === 'eagle' ? eagleRef : directory ? dirRef : filesRef).current?.click();
  }
  async function exportItems(list: Asset[]) {
    if (!list.length) return;
    if (list.length === 1) {
      run(exportOriginals(lib, list), '已请求下载原文件');
      return;
    }
    if (job.current) {
      toast('已有文件任务正在运行');
      return;
    }
    const controller = new AbortController();
    job.current = controller;
    const total = list.length;
    let count = 0;
    setExporting({ done: count, total });
    try {
      await exportOriginals(lib, list, controller.signal, (done) => {
        count = done;
        if (done % 8 === 0 || done === total) setExporting({ done, total });
      });
      toast((controller.signal.aborted ? '已停止，' : '') + '已导出 ' + count + ' 个原文件');
    } catch (err) {
      if (!(err instanceof Error && err.name === 'AbortError')) {
        toast('导出中断，已完成 ' + count + ' 项。' + messageOf(err));
      }
    } finally {
      job.current = null;
      setExporting(undefined);
    }
  }
  async function importInputs(files: InputFile[], migrate = false, target: Destination = {}) {
    if (job.current) {
      toast('已有文件任务正在运行');
      return;
    }
    if (lib.store.kind === 'demo') {
      toast('请先返回自己的素材库，再导入个人文件');
      return;
    }
    if (!files.length) {
      toast('未找到可导入的文件');
      return;
    }
    const controller = new AbortController();
    job.current = controller;
    let folder = filters.scope === 'folder' ? filters.folder : '';
    let assigned = filters.tags;
    if (target.folder) {
      folder = target.folder.id;
      assigned = [];
      navigate({ scope: 'folder', folder });
    } else if (target.tag) {
      folder = '';
      assigned = [target.tag];
      navigate({ tags: assigned });
    } else if (filters.scope === 'trash') navigate({});
    try {
      const plan =
        migrate || looksLikeEagle(files)
          ? await readEagle(files, controller.signal, (done, total) => {
              setMigration('正在读取 Eagle 元数据 ' + done + ' / ' + total);
            })
          : undefined;
      setMigration('');
      if (controller.signal.aborted) {
        toast('已停止迁入');
        return;
      }
      const stats = await importFiles(
        lib,
        plan?.files ?? files,
        folder,
        assigned,
        controller.signal,
        setProgress,
      );
      if (plan) {
        stats.failed += plan.failed;
        stats.ignored += plan.ignored;
        stats.errors = [...plan.errors, ...stats.errors].slice(0, 5);
      }
      const parts = [
        controller.signal.aborted
          ? '已停止，保留 ' + stats.added + ' 项'
          : '已导入 ' + stats.added + ' 项',
      ];
      if (stats.duplicates) parts.push('重复 ' + stats.duplicates);
      if (stats.restored) parts.push('恢复 ' + stats.restored);
      if (stats.ignored) parts.push('跳过 ' + stats.ignored);
      if (stats.failed) parts.push('失败 ' + stats.failed);
      toast(parts.join(' · '));
      if (stats.errors.length) show({ type: 'errors', messages: stats.errors });
    } catch (err) {
      toast('导入中断，已保存的批次仍保留。' + messageOf(err));
    } finally {
      job.current = null;
      setProgress(undefined);
      setMigration('');
    }
  }
  function inputChange(e: ChangeEvent<HTMLInputElement>) {
    const files = fromFiles(e.currentTarget.files ?? []);
    e.currentTarget.value = '';
    if (files.length) void importInputs(files, e.currentTarget === eagleRef.current);
  }
  function destination(target: EventTarget): Destination {
    if (!(target instanceof Element)) return {};
    const row = target.closest<HTMLElement>('[data-import-folder], [data-import-tag]')?.dataset;
    if (row?.importFolder)
      return { folder: lib.catalog.folders.find((f) => f.id === row.importFolder) };
    if (row?.importTag && summary.tags.has(row.importTag)) return { tag: row.importTag };
    return {};
  }
  async function drop(e: DragEvent) {
    e.preventDefault();
    drags.current = 0;
    setDragging(undefined);
    if (
      busy ||
      job.current ||
      !e.dataTransfer.types.includes('Files') ||
      e.dataTransfer.types.includes(dragType)
    )
      return;
    const target = destination(e.target);
    const controller = new AbortController();
    job.current = controller;
    setScanning(0);
    try {
      const files = await fromDrop(e.dataTransfer, controller.signal, setScanning);
      setScanning(undefined);
      job.current = null;
      if (controller.signal.aborted) {
        toast('已停止扫描，没有导入文件');
        return;
      }
      await importInputs(files, false, target);
    } catch (err) {
      toast(messageOf(err));
    } finally {
      if (job.current === controller) job.current = null;
      setScanning(undefined);
    }
  }
  useEffect(() => {
    const leave = (event: BeforeUnloadEvent) => {
      if (busy || lib.saving || lib.needsBackup) {
        event.preventDefault();
        event.returnValue = true;
      }
    };
    const paste = (event: ClipboardEvent) => {
      if (
        modal ||
        previewId ||
        comparing ||
        isEditable(event.target) ||
        !event.clipboardData?.files.length
      )
        return;
      event.preventDefault();
      void importInputs(fromFiles(event.clipboardData.files));
    };
    const keydown = (e: KeyboardEvent) => {
      if (
        modal ||
        comparing ||
        previewId ||
        e.defaultPrevented ||
        e.isComposing ||
        document.querySelector('.floating')
      )
        return;
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      if (mod && key === 'j') {
        e.preventDefault();
        show({ type: 'jump' });
        return;
      }
      if (mod && key === 'k') {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
        return;
      }
      if (isEditable(e.target)) return;
      if (e.repeat && !mod && !e.altKey && /^(f|[0-5]|delete)$/.test(key)) {
        e.preventDefault();
        return;
      }
      if (mod) {
        if (key === 'a') select(idList(items));
        else if (key === 'z' && !e.shiftKey) undo();
        else if (key === 'o') choose(false);
        else return;
        e.preventDefault();
        return;
      }
      if (e.altKey) {
        if (e.key === 'ArrowLeft') travel(-1);
        else if (e.key === 'ArrowRight') travel(1);
        else return;
      } else if (key === '/') searchRef.current?.focus();
      else if (key === 'tab' && !e.shiftKey && e.target === document.body && focus && !narrow)
        setFocusMode((on) => !on);
      else if (key === 'j')
        show({
          type: 'jump',
          assign:
            e.shiftKey && selected.length && !selected[0].removed ? idList(selected) : undefined,
        });
      else if (key === '?') show({ type: 'keys' });
      else if (key === 'i') inspect(!right);
      else if (key === 'escape') {
        select([]);
        if (narrow) setSidebar(false);
      } else if (key.startsWith('arrow') && items.length) {
        const i = focus ? items.indexOf(focus) : -1;
        const next =
          i < 0
            ? 0
            : key === 'arrowright'
              ? Math.min(i + 1, items.length - 1)
              : key === 'arrowleft'
                ? Math.max(i - 1, 0)
                : (gallery.current?.vertical(i, key === 'arrowup' ? -1 : 1) ?? i);
        if (e.shiftKey) {
          const between = items.slice(Math.min(Math.max(i, 0), next), Math.max(i, next) + 1);
          select([...selection.ids, ...idList(between)], items[next].id);
          gallery.current?.scrollTo(next);
        } else move(next);
      } else if (!focus) return;
      else if (key === ' ' || key === 'enter') {
        if (e.target instanceof HTMLButtonElement && e.target.matches(':focus-visible')) return;
        preview(focus);
      } else if (key === 'c' && compare) compare();
      else if (key === 'delete') trash(selected);
      else if (focus.removed) return;
      else if (key === 'f') favorite(selected);
      else if (key === 't') tag(selected);
      else if (key === 'f2') rename(selected);
      else if (/^[0-5]$/.test(key))
        run(
          lib.edit(idList(selected), '评分', () => ({ rating: Number(key) })),
          key === '0' ? '已清除评分' : '已评为 ' + key + ' 星',
          true,
        );
      else return;
      e.preventDefault();
    };
    window.addEventListener('keydown', keydown);
    window.addEventListener('paste', paste);
    window.addEventListener('beforeunload', leave);
    return () => {
      window.removeEventListener('keydown', keydown);
      window.removeEventListener('paste', paste);
      window.removeEventListener('beforeunload', leave);
    };
  });
  const context: Desk = {
    lib,
    summary,
    revision,
    filters,
    items,
    activeSmart: place.smart,
    filter,
    navigate,
    selected,
    ids: selection.ids,
    focus,
    select,
    inspect,
    show,
    toast,
    run,
    undo,
    preview,
    compare,
    rename,
    favorite,
    trash,
    purge,
    tag,
    choose,
    exportItems,
    storage,
    busy,
    dark,
    toggleTheme: () => setDark(!dark),
  };
  const canUndo = !!lib.undoLabel;
  const notification = notice && (
    <div className="toast" role="status">
      <span>{notice.message}</span>
      {notice.undo && canUndo && <button onClick={undo}>撤销</button>}
      <IconButton title="关闭提示" icon={X} size={14} onClick={() => setNotice(undefined)} />
    </div>
  );
  return (
    <div
      className={'workspace' + (sidebar ? ' with-sidebar' : '')}
      inert={switching}
      aria-busy={switching}
      onFocusCapture={(e) => {
        if (!e.target.closest('dialog, .floating')) lastFocus.current = e.target;
      }}
      onDragEnter={(e) => {
        if (e.dataTransfer.types.includes('Files')) {
          e.preventDefault();
          drags.current++;
          setDragging(destination(e.target));
        }
      }}
      onDragLeave={() => {
        if (--drags.current <= 0) {
          drags.current = 0;
          setDragging(undefined);
        }
      }}
      onDragOver={(e) => {
        e.preventDefault();
        if (e.dataTransfer.types.includes('Files')) e.dataTransfer.dropEffect = 'copy';
      }}
      onDrop={drop}
    >
      <LibrarySurface desk={context} covered={previewing}>
        <input
          type="file"
          multiple
          hidden
          accept={extensions.map((ext) => '.' + ext).join(',')}
          aria-label="选择文件"
          ref={filesRef}
          onChange={inputChange}
        />
        <input
          type="file"
          multiple
          hidden
          aria-label="选择文件夹"
          ref={dirRef}
          onChange={inputChange}
        />
        <input
          type="file"
          multiple
          hidden
          aria-label="选择 Eagle 资源库目录"
          ref={eagleRef}
          onChange={inputChange}
        />
        {sidebar && <Sidebar />}
        {narrow && sidebar && (
          <button
            aria-label="关闭侧栏"
            className="nav-backdrop"
            onClick={() => setSidebar(false)}
          />
        )}
        <main>
          <Toolbar
            compactSearch={width <= 410}
            sidebar={sidebar}
            right={right}
            toggleSidebar={() => {
              setFocusMode(false);
              setSidebar(!sidebar);
            }}
            toggleRight={() => inspect(!right)}
            back={history.at > 0 ? () => travel(-1) : undefined}
            forward={history.at < history.places.length - 1 ? () => travel(1) : undefined}
            searchRef={searchRef}
            firstResult={firstResult}
          />
          {lib.store.kind === 'demo' ? (
            <div className="banner">
              <span>示例库 · 编辑仅在本次体验中生效</span>
              <button onClick={() => storage('return')}>
                返回我的素材库 <ChevronRight size={14} />
              </button>
            </div>
          ) : recent ? (
            <div className="banner">
              <span>上次打开的素材库需要重新授权</span>
              <button onClick={() => storage('resume')} disabled={busy}>
                继续打开「{recent}」 <ChevronRight size={14} />
              </button>
              <IconButton icon={X} title="忘记此库" onClick={dismissRecent} />
            </div>
          ) : lib.store.kind === 'memory' ? (
            <div className="banner warning">
              当前为临时库，关闭后会丢失内容。
              <button onClick={() => show({ type: 'library' })}>选择存储位置</button>
            </div>
          ) : null}
          <div className="work-area">
            <div className="collection">
              <Heading
                order={order}
                setOrder={setOrder}
                view={view}
                setView={setView}
                labels={labels}
                setLabels={setLabels}
              />
              <FilterChips />
              <Gallery
                ref={gallery}
                view={view}
                size={size}
                setSize={setSize}
                labels={labels}
                reset={deferred}
              />
            </div>
            {right && <Inspector />}
          </div>
          <footer>
            <StorageStatus lib={lib} open={() => show({ type: 'library' })} />
            {canUndo && (
              <IconButton
                icon={Undo2}
                size={15}
                title={'撤销' + lib.undoLabel + ' (Ctrl+Z)'}
                onClick={undo}
              />
            )}
            <span className="summary-count" title={countLabel}>
              <span className={compactCount ? 'sr-only' : undefined}>{countLabel}</span>
              {compactCount && (
                <span aria-hidden="true">
                  {sorting && <LoaderCircle className="spinning" size={12} />}
                  {counts}
                </span>
              )}
            </span>
            {view !== 'list' && (
              <div className="size-controls">
                <IconButton
                  title="缩小缩略图"
                  icon={Minus}
                  size={13}
                  onClick={() => setSize(Math.max(110, size - 20))}
                />
                <input
                  type="range"
                  aria-label="缩略图大小"
                  min="110"
                  max="360"
                  value={size}
                  onChange={(e) => setSize(Number(e.target.value))}
                />
                <IconButton
                  title="放大缩略图"
                  icon={Plus}
                  size={13}
                  onClick={() => setSize(Math.min(360, size + 20))}
                />
              </div>
            )}
          </footer>
          {dragging && (
            <div className="drop-overlay">
              <ImagePlus size={42} />
              <b>
                {dragging.folder
                  ? '导入到「' + dragging.folder.name + '」'
                  : dragging.tag
                    ? '导入并添加「' + dragging.tag + '」标签'
                    : '松开以导入素材'}
              </b>
              <span>保留原图和目录层级，也可拖到左侧文件夹或标签</span>
            </div>
          )}
        </main>
      </LibrarySurface>
      <Context.Provider value={context}>
        {busy && (
          <div className="progress-card" role="status">
            <div className="line">
              <b>
                {exporting
                  ? '正在导出原文件'
                  : migration || (progress ? '正在导入' : '正在扫描文件夹 · ' + scanning + ' 项')}
              </b>
              <button className="quiet-link" onClick={() => job.current?.abort()}>
                停止
              </button>
            </div>
            {exporting && (
              <>
                <progress max={exporting.total} value={exporting.done} />
                <span>
                  已导出 {exporting.done} / {exporting.total} · 同名文件自动编号
                </span>
              </>
            )}
            {progress && (
              <>
                <progress max={Math.max(progress.total, 1)} value={progress.done} />
                <span>
                  已处理 {progress.done} / {progress.total} · 已保存 {progress.added} · 重复{' '}
                  {progress.duplicates}
                </span>
              </>
            )}
          </div>
        )}
        {previewIndex < 0 && notification}
        {comparing && compare && <Compare close={() => setComparing(false)} />}
        {previewIndex >= 0 && (
          <Preview
            initialMark={previewMark}
            item={items[previewIndex]}
            index={previewIndex}
            move={move}
            close={() => setPreviewId('')}
            notification={notification}
          />
        )}
        {modal && <Dialogs request={modal} />}
      </Context.Provider>
    </div>
  );
}
