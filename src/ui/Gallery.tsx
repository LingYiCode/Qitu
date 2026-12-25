// SPDX-License-Identifier: AGPL-3.0-only
import {
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type Ref,
} from 'react';
import {
  ArrowUpRight,
  Check,
  FileSearch,
  FolderOpen,
  Heart,
  ImagePlus,
  Play,
  Star,
  Trash2,
  ZoomIn,
} from 'lucide-react';
import { covers } from '../art.ts';
import { emptyFilters, formatBytes, formatDuration, isVideo, type Asset } from '../core/model.ts';
import { useMarquee } from './useMarquee.ts';
import { useGalleryMotion } from './useGalleryMotion.ts';
import { layout, anchoredTop, verticalNeighbor, type View } from '../core/layout.ts';
import { Floating, Rating } from './common.tsx';
import { dragType, formatDate, useDesk } from './desk.ts';
import { ItemMenu, SelectionBar } from './Inspector.tsx';
import { Thumbnail } from './media.tsx';
import { Peek } from './Peek.tsx';

function Empty() {
  const { lib, choose, busy, navigate, filters, storage } = useDesk();
  const first = lib.catalog.assets.size === 0 && filters.scope === 'all' && !filters.text;
  const trash = filters.scope === 'trash';
  const folder = filters.scope === 'folder';
  if (!first)
    return (
      <div className="empty small-empty">
        {trash ? <Trash2 /> : <FileSearch />}
        <h2>
          {trash ? '回收站中没有匹配素材' : folder ? '此文件夹中没有匹配素材' : '没有找到素材'}
        </h2>
        <p>试试更少的筛选条件，或返回全部素材。</p>
        <div className="button-pair">
          <button className="btn" onClick={() => navigate(emptyFilters)}>
            全部素材
          </button>
          {folder && (
            <button className="btn primary" disabled={busy} onClick={() => choose(false)}>
              导入到此处
            </button>
          )}
        </div>
      </div>
    );
  return (
    <div className="empty welcome">
      <div className="welcome-art" aria-hidden="true">
        {covers.map((src, i) => (
          <div key={i}>
            <img src={src} draggable={false} />
          </div>
        ))}
      </div>
      <h2>把灵感拖到这里</h2>
      <p>拖入图片、视频或整个文件夹，也可以直接粘贴图片</p>
      <div className="button-pair">
        <button
          className="btn primary"
          title="导入文件 (Ctrl+O)"
          aria-keyshortcuts="Control+O Meta+O"
          disabled={busy}
          onClick={() => choose(false)}
        >
          <ImagePlus size={17} />
          导入文件
        </button>
        <button className="btn" disabled={busy} onClick={() => choose(true)}>
          <FolderOpen size={17} />
          导入文件夹
        </button>
      </div>
      <button className="demo-link" disabled={busy} onClick={() => storage('demo')}>
        先逛逛示例库 <ArrowUpRight size={15} />
      </button>
      {lib.store.kind !== 'disk' && (
        <div className="storage-tip">
          <span>
            {lib.store.kind === 'browser' ? '素材将保存在当前浏览器。' : '当前库仅临时保存。'}
          </span>
          <button onClick={() => storage('disk')} disabled={busy}>
            使用本地文件夹存储
          </button>
        </div>
      )}
    </div>
  );
}

export type GalleryControl = {
  vertical: (index: number, direction: -1 | 1) => number;
  scrollTo: (index: number) => void;
};
type Props = {
  ref: Ref<GalleryControl>;
  view: View;
  size: number;
  setSize: (size: number) => void;
  labels: boolean;
  reset: unknown;
};
export function Gallery({ ref, view, size, setSize, labels, reset }: Props) {
  const { lib, items, selected, focus, ids, select, preview, favorite } = useDesk();
  const viewport = useRef<HTMLDivElement>(null);
  const surface = useRef<HTMLDivElement>(null);
  const [area, setArea] = useState({ width: 0, height: 0 });
  const [{ top, lead }, setWindow] = useState({ top: 0, lead: 0 });
  const raf = useRef(0);
  const idle = useRef(0);
  function setTop(top: number, scrolling = false) {
    if (!scrolling) cancelAnimationFrame(raf.current);
    clearTimeout(idle.current);
    setWindow((previous) => {
      // Decode up to two frames ahead in the direction of travel. Jumps and
      // anchor corrections use the ordinary symmetric buffer immediately.
      const delta = top - previous.top;
      const lead =
        scrolling && Math.abs(delta) < area.height
          ? Math.max(-240, Math.min(240, Math.round(delta * 2)))
          : 0;
      return !delta && previous.lead === lead ? previous : { top, lead };
    });
    if (scrolling)
      idle.current = window.setTimeout(() => {
        setWindow((prev) => (prev.lead ? { top: prev.top, lead: 0 } : prev));
      }, 180);
  }
  const anchor = useRef('');
  const pointer = useRef<{ index: number; y: number; fraction: number } | undefined>(undefined);
  const [menu, setMenu] = useState<{ x: number; y: number; items: Asset[] }>();
  const grid = useMemo(
    () => layout(area.width ? items : [], area.width, size, view, labels),
    [items, area.width, size, view, labels],
  );
  const { rect, handlers } = useMarquee(grid, surface);
  const lastGrid = useRef({ grid, items });
  useLayoutEffect(() => {
    const before = lastGrid.current;
    lastGrid.current = { grid, items };
    const zoom = pointer.current;
    pointer.current = undefined;
    if (!viewport.current || before.items !== items || before.grid === grid || (!top && !zoom))
      return;
    // Scrolling a focused card into view may consume the top padding. Restore that
    // gap when zooming the intact first row instead of pushing it under the toolbar.
    if (
      zoom &&
      before.grid.tile(zoom.index).y === 0 &&
      viewport.current.scrollTop <= surface.current!.offsetTop
    ) {
      viewport.current.scrollTop = 0;
      setTop(0);
      return;
    }
    const next = anchoredTop(
      before.grid,
      grid,
      top,
      area.height,
      focus ? items.indexOf(focus) : -1,
      zoom,
    );
    viewport.current.scrollTop = next;
    setTop(viewport.current.scrollTop);
  }, [grid, items]);
  useGalleryMotion(viewport, grid, items, view, top);
  useEffect(() => {
    const box = viewport.current!;
    if (view === 'list') return;
    let pending = size;
    function zoom(event: WheelEvent) {
      if (!event.altKey || !event.deltaY) return;
      event.preventDefault();
      const next = Math.max(110, Math.min(360, pending - Math.sign(event.deltaY) * 15));
      if (next === pending) return;
      const card = event.target instanceof Element ? event.target.closest('.asset') : null;
      const index = Number(card?.getAttribute('aria-posinset')) - 1;
      pointer.current = undefined;
      if (card && index >= 0 && index < items.length) {
        const rect = card.getBoundingClientRect();
        pointer.current = {
          index,
          y: event.clientY - box.getBoundingClientRect().top - surface.current!.offsetTop,
          fraction: (event.clientY - rect.top) / Math.max(1, rect.height),
        };
      }
      pending = next;
      setSize(next);
    }
    box.addEventListener('wheel', zoom, { passive: false });
    return () => box.removeEventListener('wheel', zoom);
  }, [view, size, setSize, items.length]);
  useLayoutEffect(() => {
    const observer = new ResizeObserver(() => {
      if (!surface.current || !viewport.current) return;
      const width = surface.current.clientWidth,
        height = viewport.current.clientHeight;
      setArea((prev) =>
        prev.width === width && prev.height === height ? prev : { width, height },
      );
    });
    observer.observe(viewport.current!);
    observer.observe(surface.current!);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(raf.current);
      clearTimeout(idle.current);
    };
  }, []);
  useLayoutEffect(() => {
    viewport.current!.scrollTop = 0;
    setTop(0);
    anchor.current = '';
  }, [reset]);
  useEffect(() => {
    setMenu(undefined);
  }, [reset]);
  useImperativeHandle(
    ref,
    () => ({
      vertical: (index, direction) =>
        area.width ? verticalNeighbor(grid, index, direction) : index,
      scrollTo(index: number) {
        if (index < 0 || index >= items.length || !area.width) return;
        const box = viewport.current!,
          cell = grid.tile(index);
        if (cell.y < box.scrollTop) box.scrollTop = cell.y;
        else if (cell.y + cell.h + 24 > box.scrollTop + box.clientHeight)
          box.scrollTop = cell.y + cell.h + 24 - box.clientHeight;
        setTop(box.scrollTop);
      },
    }),
    [grid, items.length],
  );
  const visible = area.width
    ? grid.visible(top + Math.min(lead, 0), area.height + Math.abs(lead))
    : [];
  function click(index: number, e: MouseEvent, additive = false) {
    const item = items[index];
    if (e.shiftKey && (anchor.current || focus)) {
      const start = items.findIndex((a) => a.id === (anchor.current || focus?.id));
      if (start >= 0) {
        const range = items
          .slice(Math.min(start, index), Math.max(start, index) + 1)
          .map((a) => a.id);
        select(e.ctrlKey || e.metaKey ? [...ids, ...range] : range, item.id);
        return;
      }
    }
    anchor.current = item.id;
    if (e.ctrlKey || e.metaKey || additive) {
      const next = new Set(ids);
      if (next.has(item.id)) next.delete(item.id);
      else next.add(item.id);
      select([...next], next.has(item.id) ? item.id : undefined);
    } else select([item.id]);
  }
  return (
    <div className="gallery-shell">
      <div
        className={'viewport ' + view}
        ref={viewport}
        {...handlers}
        onScroll={(e) => {
          if (menu) setMenu(undefined);
          const y = e.currentTarget.scrollTop;
          cancelAnimationFrame(raf.current);
          raf.current = requestAnimationFrame(() => setTop(y, true));
        }}
      >
        {!items.length && <Empty />}
        <div
          ref={surface}
          className="gallery"
          role="listbox"
          aria-label="素材列表"
          aria-multiselectable="true"
          style={{ height: grid.height }}
        >
          {rect && <div aria-hidden="true" className="marquee" style={rect} />}
          {visible.map((tile) => {
            const a = items[tile.index];
            const on = ids.has(a.id);
            return (
              <div
                key={a.id}
                role="option"
                aria-selected={on}
                aria-label={a.name}
                aria-posinset={tile.index + 1}
                aria-setsize={items.length}
                data-id={a.id}
                draggable={!a.removed}
                title={a.name + '.' + a.ext + ' · ' + a.width + ' × ' + a.height}
                className={
                  'asset' +
                  (on ? ' selected' : '') +
                  (!labels && view !== 'list' ? ' no-label' : '')
                }
                style={{
                  width: tile.w,
                  height: tile.h,
                  transform: 'translate(' + tile.x + 'px,' + tile.y + 'px)',
                }}
                onClick={(e) => click(tile.index, e)}
                onDoubleClick={(e) => {
                  e.preventDefault();
                  preview(a);
                }}
                onDragStart={(e) => {
                  const dragIds = on ? [...ids] : [a.id];
                  if (!on) select(dragIds);
                  e.dataTransfer.effectAllowed = 'copy';
                  e.dataTransfer.setData(dragType, dragIds.join(','));
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  if (!on) select([a.id]);
                  setMenu({ x: e.clientX, y: e.clientY, items: on ? selected : [a] });
                }}
              >
                <div
                  className="asset-thumb"
                  style={{ backgroundColor: a.colors[0] ? a.colors[0] + '20' : undefined }}
                >
                  <Thumbnail lib={lib} item={a} surface="gallery" />
                  <button
                    className={'asset-check' + (on ? ' on' : '')}
                    aria-label={on ? '取消选中' : '选中素材'}
                    aria-pressed={on}
                    onDoubleClick={(e) => e.stopPropagation()}
                    onClick={(e) => {
                      e.stopPropagation();
                      click(tile.index, e, true);
                    }}
                  >
                    {on && <Check size={13} strokeWidth={3} />}
                  </button>
                  {!a.removed && (
                    <button
                      className={'asset-like' + (a.favorite ? ' on' : '')}
                      aria-label={a.favorite ? '取消收藏' : '收藏'}
                      aria-pressed={a.favorite}
                      onDoubleClick={(e) => e.stopPropagation()}
                      onClick={(e) => {
                        e.stopPropagation();
                        favorite([a]);
                      }}
                    >
                      <Heart size={15} />
                    </button>
                  )}
                  {view !== 'list' && tile.w >= 104 && tile.h >= 94 && !isVideo(a.ext) && (
                    <button
                      className="asset-peek"
                      aria-label="速览图片"
                      title="速览图片 · 按住 Z 滑过多张图片"
                      onMouseDown={(e) => e.preventDefault()}
                      onDoubleClick={(e) => e.stopPropagation()}
                    >
                      <ZoomIn size={15} />
                    </button>
                  )}
                  {isVideo(a.ext) && (
                    <span className="video-flag">
                      <Play size={11} />
                      {formatDuration(a.duration)}
                    </span>
                  )}
                  {a.ext === 'gif' && <span className="video-flag">GIF</span>}
                  {a.rating > 0 && view !== 'list' && (
                    <span className="score">
                      <Star size={12} />
                      {a.rating}
                    </span>
                  )}
                </div>
                {(labels || view === 'list') && (
                  <div className="asset-caption">
                    <span>{a.name}</span>
                    <small>
                      {a.ext.toUpperCase()}
                      <i />
                      {a.width} × {a.height}
                    </small>
                  </div>
                )}
                {view === 'list' && (
                  <>
                    <span className="list-tags">{a.tags.slice(0, 3).join(' · ')}</span>
                    <Rating value={a.rating} small />
                    <span className="list-size">{formatBytes(a.size)}</span>
                    <span className="list-date">{formatDate(a.created)}</span>
                  </>
                )}
              </div>
            );
          })}
        </div>
      </div>
      {items.length > 0 && <Peek lib={lib} viewport={viewport} grid={grid} />}
      {menu && (
        <Floating point={menu} width={222} close={() => setMenu(undefined)}>
          <ItemMenu items={menu.items} close={() => setMenu(undefined)} />
        </Floating>
      )}
      <SelectionBar />
    </div>
  );
}
