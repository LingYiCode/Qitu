// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Download,
  ScanLine,
  Eye,
  EyeOff,
  Fullscreen,
  PencilLine,
  MessageSquarePlus,
  Heart,
  ImageOff,
  Maximize,
  Minimize,
  Minus,
  PanelRight,
  Plus,
  StepForward,
  X,
} from 'lucide-react';
import { MarkOverlay } from './Marks.tsx';
import { revealRegion } from '../core/marks.ts';
import { formatBytes, formatDuration, isVideo, type Asset, type Mark } from '../core/model.ts';
import { IconButton, Rating } from './common.tsx';
import { Inspector } from './Inspector.tsx';
import { isEditable, useDesk } from './desk.ts';
import { Thumbnail, useMedia, useWarmPreviews, type PendingRead } from './media.tsx';
import { usePreviewMotion } from './useGalleryMotion.ts';
import { usePresentation } from './usePresentation.ts';

const centered = { scale: 0, x: 0, y: 0 };
export function Preview({
  item,
  initialMark,
  index,
  move,
  close,
  notification,
}: {
  item: Asset;
  initialMark?: Mark;
  index: number;
  move: (i: number) => void;
  close: () => void;
  notification?: ReactNode;
}) {
  const { lib, items, run, favorite, trash, undo, exportItems, show, toast } = useDesk();
  const [details, setDetails] = useState(false);
  const [advance, setAdvance] = useState(false);
  const [drawing, setDrawing] = useState(false);
  const [showMarks, setShowMarks] = useState(true);
  const [active, setActive] = useState('');
  const selectedMark = item.marks?.find((m) => m.id === active);
  const firstMark = useRef(initialMark);
  const [loaded, setLoaded] = useState('');
  const openTags = () => {
    setDetails(true);
    requestAnimationFrame(() =>
      dialog.current?.querySelector<HTMLInputElement>('input[aria-label="添加标签"]')?.focus(),
    );
  };
  const held = useRef<(PendingRead & { key: string }) | null>(null);
  const media = useMedia(lib, item, false, held);
  useWarmPreviews(lib, items, index);
  const area = useRef<HTMLDivElement>(null);
  const [bounds, setBounds] = useState({ width: 0, height: 0 });
  const [pos, setPos] = useState(centered);
  const [failed, setFailed] = useState(false);
  const drag = useRef<{ x: number; y: number } | null>(null);
  const video = isVideo(item.ext);
  const dialog = useRef<HTMLDialogElement>(null);
  const presentation = usePresentation(dialog);
  const measured = Math.max(
    0.00001,
    Math.min(bounds.width / item.width, bounds.height / item.height),
  );
  const fit = presentation.active ? measured : Math.min(measured, 1);
  const scale = pos.scale || fit;
  function reveal(mark: Mark) {
    setDrawing(false);
    setShowMarks(true);
    setActive(mark.id);
    const node = area.current!;
    if (window.innerWidth < 621) setDetails(false);
    if (mark.kind === 'time') {
      const player = node.querySelector('video');
      if (player) {
        player.pause();
        player.currentTime = mark.time;
      }
    } else {
      setPos(
        revealRegion(mark.region, item.width, item.height, node.clientWidth, node.clientHeight),
      );
    }
  }
  function annotate() {
    if (item.removed || failed) return;
    if (video) {
      const player = area.current?.querySelector('video');
      if (!player || player.readyState < 1) {
        toast('正在读取视频，请稍候');
        return;
      }
      player.pause();
      show({
        type: 'mark',
        assetId: item.id,
        mark: { id: '', text: '', kind: 'time', time: player.currentTime },
      });
    } else {
      setActive('');
      setShowMarks(true);
      setDrawing(!drawing);
    }
  }
  function rate(rating: number) {
    const step = advance && rating > 0 && index + 1 < items.length;
    run(
      lib.edit([item.id], '评分', () => ({ rating })),
      step ? item.name + ' · 已评为 ' + rating + ' 星' : undefined,
      true,
    );
    if (step) move(index + 1);
  }
  useLayoutEffect(() => {
    const node = dialog.current!;
    node.showModal();
    // The stage size depends on the viewport and panels, never the current
    // image. Reuse it across a burst instead of forcing layout on each frame.
    const stage = area.current!;
    setBounds({ width: stage.clientWidth, height: stage.clientHeight });
    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect;
      setBounds((old) => (old.width === width && old.height === height ? old : { width, height }));
    });
    observer.observe(stage);
    return () => {
      observer.disconnect();
      node.close();
    };
  }, []);
  usePreviewMotion(area, item.id, index);
  useLayoutEffect(() => {
    setPos(centered);
    setActive('');
    setDrawing(false);
    drag.current = null;
    setFailed(false);
    if (firstMark.current) {
      reveal(firstMark.current);
      firstMark.current = undefined;
    }
  }, [item.id, item.width, item.height]);
  function zoom(factor: number, x = 0, y = 0) {
    setPos((prev) => {
      const current = prev.scale || fit;
      const next = Math.max(fit * 0.2, Math.min(Math.max(16, fit), current * factor));
      const change = next / current;
      return { scale: next, x: x - (x - prev.x) * change, y: y - (y - prev.y) * change };
    });
  }
  useEffect(() => {
    const node = area.current!;
    const wheel = (event: WheelEvent) => {
      if (video) return;
      event.preventDefault();
      const rect = node.getBoundingClientRect();
      zoom(
        Math.exp(-Math.sign(event.deltaY) * 0.15),
        event.clientX - rect.left - rect.width / 2,
        event.clientY - rect.top - rect.height / 2,
      );
    };
    node.addEventListener('wheel', wheel, { passive: false });
    return () => node.removeEventListener('wheel', wheel);
  }, [fit, video]);
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      const fullKey =
        event.key === 'F5' && !event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey;
      const menu = document.querySelector('.floating');
      // Escape belongs to the menu first. Cancel the browser's default
      // dismissal of the enclosing modal while the popup handles the key.
      if (fullKey || (menu && event.key === 'Escape')) event.preventDefault();
      if (event.isComposing || menu || document.querySelector('dialog.dialog[open]')) return;
      if (event.key === 'Escape' && event.repeat) {
        event.preventDefault();
        return;
      }
      if (isEditable(event.target)) {
        if (event.key === 'Escape') {
          event.preventDefault();
          (event.target as HTMLElement).blur();
        }
        return;
      }
      if (fullKey) {
        if (!event.repeat) void presentation.toggle();
        return;
      }
      if (
        (event.key === ' ' || event.key === 'Enter') &&
        event.target instanceof HTMLButtonElement &&
        (presentation.active || event.target.classList.contains('presentation-toggle'))
      )
        return;
      if (presentation.active) {
        if (event.key === 'Escape') {
          event.preventDefault();
          presentation.exit();
          return;
        }
        if (
          !['ArrowLeft', 'ArrowRight', '0', '+', '=', '-'].includes(event.key) &&
          !(video && event.key === ' ')
        )
          return;
      }
      if ((event.metaKey || event.ctrlKey) && !event.shiftKey && event.key.toLowerCase() === 'z') {
        event.preventDefault();
        undo();
        return;
      }
      if (event.altKey || event.metaKey || event.ctrlKey) return;
      if (event.key === 'Escape' && drawing) setDrawing(false);
      else if (event.key === 'Escape' && selectedMark) setActive('');
      else if (event.key.toLowerCase() === 'c' && !event.repeat) annotate();
      else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
        const next = index + (event.key === 'ArrowRight' ? 1 : -1);
        const target = items[next];
        if (target)
          held.current =
            event.repeat && !isVideo(target.ext) ? { key: event.key, id: target.id } : null;
        move(next);
      } else if (event.key === ' ' || event.key === 'Enter' || event.key === 'Escape') {
        if (video && event.key === ' ') {
          const player = area.current?.querySelector('video');
          if (player) {
            if (player.paused) void player.play().catch(() => {});
            else player.pause();
          }
        } else close();
      } else if (event.key === '0') setPos(centered);
      else if (['+', '='].includes(event.key)) zoom(1.25);
      else if (event.key === '-') zoom(0.8);
      else if (event.key.toLowerCase() === 'f' && !item.removed) favorite([item]);
      else if (event.key.toLowerCase() === 'i') setDetails((open) => !open);
      else if (event.key.toLowerCase() === 'a' && !item.removed && !event.repeat)
        setAdvance((on) => !on);
      else if (event.key.toLowerCase() === 't' && !item.removed) openTags();
      else if (event.key === 'Delete') trash([item]);
      else if (/^[1-5]$/.test(event.key) && !item.removed && !event.repeat) rate(Number(event.key));
      else return;
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    window.addEventListener('keydown', key, true);
    return () => window.removeEventListener('keydown', key, true);
  });
  useEffect(() => {
    const listeners = new AbortController();
    const clear = () => {
      held.current = null;
    };
    const release = (event: KeyboardEvent) => {
      const request = held.current;
      if (!request || request.key !== event.key) return;
      if (
        event.isComposing ||
        isEditable(event.target) ||
        document.querySelector('.floating, dialog.dialog[open]')
      )
        return clear();
      // Keyup can arrive before the new item's effect registers its timer.
      request.released = true;
      request.start?.();
    };
    window.addEventListener('keyup', release, { capture: true, signal: listeners.signal });
    window.addEventListener('blur', clear, { signal: listeners.signal });
    return () => listeners.abort();
  }, []);
  const start = Math.max(0, Math.min(items.length - 9, index - 4));
  return (
    <dialog
      className={'preview' + (presentation.active ? ' presenting' : details ? ' has-details' : '')}
      ref={dialog}
      aria-label="素材预览"
      onCancel={(e) => {
        e.preventDefault();
        if (presentation.active) presentation.exit();
        else close();
      }}
    >
      <div className="preview-head">
        <IconButton icon={X} title="关闭预览" onClick={close} size={20} />
        <span className="preview-count">
          {index + 1} / {items.length}
        </span>
        <strong>
          {item.name}.{item.ext}
        </strong>
        {!item.removed && (
          <>
            {!!item.marks?.length && !video && (
              <IconButton
                title={showMarks ? '隐藏标注' : '显示标注'}
                icon={showMarks ? Eye : EyeOff}
                onClick={() => {
                  setDrawing(false);
                  setActive('');
                  setShowMarks(!showMarks);
                }}
              />
            )}
            <IconButton
              title={video ? '添加视频笔记 (C)' : '框选标注 (C)'}
              icon={video ? MessageSquarePlus : ScanLine}
              active={drawing}
              disabled={failed}
              onClick={annotate}
            />
            <button
              className="advance"
              title="评分后自动切换到下一项 (A)"
              aria-pressed={advance}
              onClick={() => setAdvance(!advance)}
            >
              <StepForward size={15} />
              <span>连续评分</span>
            </button>
            <Rating value={item.rating} set={rate} />
            <button
              className={'heart icon-button' + (item.favorite ? ' liked' : '')}
              aria-label="切换收藏"
              aria-pressed={item.favorite}
              onClick={() => favorite([item])}
            >
              <Heart size={19} />
            </button>
          </>
        )}
        <IconButton
          icon={PanelRight}
          title="预览详情 (I)"
          active={details}
          onClick={() => setDetails(!details)}
        />
        <IconButton icon={Download} title="导出原文件" onClick={() => exportItems([item])} />
        <IconButton
          className="presentation-toggle"
          icon={presentation.active ? Minimize : Fullscreen}
          title={presentation.active ? '退出全屏浏览 (Esc)' : '全屏浏览 (F5)'}
          onClick={() => void presentation.toggle()}
        />
      </div>
      <div
        className="preview-stage"
        ref={area}
        onDoubleClick={() => {
          if (!video && (!drawing || presentation.active))
            setPos(Math.abs(scale - 1) < 0.001 ? centered : { scale: 1, x: 0, y: 0 });
        }}
        onPointerDown={(e) => {
          if (video || (drawing && !presentation.active) || e.button !== 0) return;
          if (!presentation.active) setActive('');
          drag.current = { x: e.clientX - pos.x, y: e.clientY - pos.y };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (drag.current)
            setPos({ ...pos, x: e.clientX - drag.current.x, y: e.clientY - drag.current.y });
        }}
        onLostPointerCapture={() => {
          drag.current = null;
        }}
      >
        {media?.error || failed ? (
          <div className="failed-preview">
            <ImageOff />
            <p>无法打开原文件，请检查文件或解码支持</p>
          </div>
        ) : video && media?.url ? (
          <video
            src={media.url}
            controls
            playsInline
            preload="metadata"
            onLoadedMetadata={(e) => {
              if (selectedMark?.kind === 'time') e.currentTarget.currentTime = selectedMark.time;
            }}
            onError={() => setFailed(true)}
          />
        ) : (
          <div
            className="preview-canvas"
            style={{
              width: item.width * fit,
              height: item.height * fit,
              transform:
                'translate3d(' + pos.x + 'px,' + pos.y + 'px, 0) scale(' + scale / fit + ')',
            }}
          >
            {(!media?.url || loaded !== media.url) && (
              <Thumbnail lib={lib} item={item} surface="preview" />
            )}
            {media?.url && (
              <img
                className="original"
                key={item.id}
                decoding="async"
                style={{ opacity: loaded === media.url ? 1 : 0 }}
                onLoad={() => setLoaded(media.url!)}
                src={media.url}
                alt={item.name}
                draggable={false}
                onError={() => setFailed(true)}
              />
            )}
            {!presentation.active && !video && showMarks && (drawing || !!item.marks?.length) && (
              <MarkOverlay
                key={item.id + String(drawing)}
                item={item}
                drawing={drawing}
                selected={active}
                zoom={scale / fit}
                onSelect={(m) => (m.id === active ? setActive('') : setActive(m.id))}
                onDraw={(region) => {
                  setDrawing(false);
                  show({
                    type: 'mark',
                    assetId: item.id,
                    mark: { id: '', text: '', kind: 'area', region },
                  });
                }}
              />
            )}
          </div>
        )}
        {!presentation.active && (drawing || selectedMark) && (
          <div
            className="mark-banner"
            role="status"
            onPointerDown={(e) => e.stopPropagation()}
            onDoubleClick={(e) => e.stopPropagation()}
          >
            {drawing ? (
              <span>拖动框选标注区域，Esc 取消</span>
            ) : (
              selectedMark && (
                <>
                  {selectedMark.kind === 'time' && <b>{formatDuration(selectedMark.time)}</b>}
                  <span>{selectedMark.text}</span>
                  {!item.removed && (
                    <IconButton
                      title="编辑标注"
                      icon={PencilLine}
                      size={15}
                      onClick={() => show({ type: 'mark', assetId: item.id, mark: selectedMark })}
                    />
                  )}
                </>
              )
            )}
            <IconButton
              title="关闭标注"
              icon={X}
              size={15}
              onClick={() => {
                setActive('');
                setDrawing(false);
              }}
            />
          </div>
        )}
      </div>
      {index > 0 && (
        <IconButton
          className="page-prev"
          title="上一项"
          icon={ChevronLeft}
          size={24}
          onClick={() => move(index - 1)}
        />
      )}
      {index < items.length - 1 && (
        <IconButton
          className="page-next"
          title="下一项"
          icon={ChevronRight}
          size={24}
          onClick={() => move(index + 1)}
        />
      )}
      {details && <Inspector onMark={reveal} close={() => setDetails(false)} />}
      <div className="preview-base">
        <span>
          {item.width} × {item.height}　{formatBytes(item.size)}
        </span>
        <div className="filmstrip">
          {items.slice(start, start + 9).map((a, i) => (
            <button
              className={a.id === item.id ? 'current' : ''}
              key={a.id}
              onClick={() => move(start + i)}
              title={a.name}
            >
              <Thumbnail lib={lib} item={a} surface="strip" />
            </button>
          ))}
        </div>
        {!video ? (
          <div className="zoom-controls">
            <IconButton title="缩小" icon={Minus} onClick={() => zoom(0.8)} />
            <button title="原始尺寸" onClick={() => setPos({ scale: 1, x: 0, y: 0 })}>
              {Math.round(scale * 100)}%
            </button>
            <IconButton title="放大" icon={Plus} onClick={() => zoom(1.25)} />
            <IconButton title="适应窗口" icon={Maximize} onClick={() => setPos(centered)} />
          </div>
        ) : (
          <span />
        )}
      </div>
      {!presentation.active && notification}
    </dialog>
  );
}
