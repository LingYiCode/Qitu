// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent } from 'react';
import {
  ArrowLeftRight,
  Columns2,
  GripVertical,
  ImageOff,
  Maximize,
  Minus,
  Plus,
  SquareSplitHorizontal,
  X,
} from 'lucide-react';
import type { Asset } from '../core/model.ts';
import { IconButton } from './common.tsx';
import { useDesk } from './desk.ts';
import { Thumbnail, useMedia } from './media.tsx';

function Picture({ item, transform }: { item: Asset; transform: string }) {
  const { lib } = useDesk();
  const media = useMedia(lib, item, false);
  const [ready, setReady] = useState(false);
  const [broken, setBroken] = useState(false);
  if (media?.error || broken)
    return (
      <div className="failed-preview">
        <ImageOff />
        原文件不可用
      </div>
    );
  return (
    <div className="compare-picture" style={{ transform }}>
      {!ready && <Thumbnail item={item} lib={lib} />}
      {media?.url && (
        <img
          alt={item.name}
          draggable={false}
          src={media.url}
          decoding="async"
          onError={() => setBroken(true)}
          style={{ opacity: ready ? 1 : 0 }}
          onLoad={() => setReady(true)}
        />
      )}
    </div>
  );
}
export function Compare({ close, pair }: { close: () => void; pair?: readonly [Asset, Asset] }) {
  const desk = useDesk();
  const selected = pair ?? desk.selected;
  const [overlay, setOverlay] = useState(false);
  const [swap, setSwap] = useState(false);
  const [split, setSplit] = useState(50);
  const [zoom, setZoom] = useState(1);
  const [offset, setOffset] = useState({ x: 0, y: 0 });
  const drag = useRef<{ x: number; y: number; divider: boolean } | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const left = selected[swap ? 1 : 0],
    right = selected[swap ? 0 : 1];
  function reset() {
    setOffset({ x: 0, y: 0 });
    setZoom(1);
    setSplit(50);
  }
  function adjust(factor: number) {
    const next = Math.max(1, Math.min(12, zoom * factor));
    const change = next / zoom;
    setOffset(next === 1 ? { x: 0, y: 0 } : { x: offset.x * change, y: offset.y * change });
    setZoom(next);
  }
  function changeMode() {
    setOverlay(!overlay);
    reset();
  }
  function pan(e: PointerEvent<HTMLDivElement>) {
    if (!drag.current) return;
    if (drag.current.divider) {
      const rect = e.currentTarget.getBoundingClientRect();
      setSplit(Math.max(0, Math.min(100, (100 * (e.clientX - rect.left)) / rect.width)));
    } else if (zoom > 1) {
      setOffset({ x: e.clientX - drag.current.x, y: e.clientY - drag.current.y });
    }
  }
  useLayoutEffect(() => {
    const node = dialog.current!;
    node.showModal();
    return () => node.close();
  }, []);
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.key === 'Escape' || event.key.toLowerCase() === 'c') close();
      else if (event.key === ' ') changeMode();
      else if (event.key === '0') reset();
      else if (['+', '='].includes(event.key)) adjust(1.25);
      else if (event.key === '-') adjust(0.8);
      else if (event.key === 'ArrowRight') setSplit(Math.min(100, split + 5));
      else if (event.key === 'ArrowLeft') setSplit(Math.max(0, split - 5));
      else return;
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    window.addEventListener('keydown', key, true);
    return () => window.removeEventListener('keydown', key, true);
  });
  const transform = 'translate3d(' + offset.x + 'px,' + offset.y + 'px,0) scale(' + zoom + ')';
  return (
    <dialog
      ref={dialog}
      className="preview compare"
      aria-label="双图对比"
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
    >
      <div className="preview-head">
        <IconButton title="退出对比" icon={X} onClick={close} size={20} />
        <b>双图对比</b>
        <div className="segmented">
          <button
            className={!overlay ? 'active' : ''}
            onClick={() => {
              setOverlay(false);
              reset();
            }}
          >
            <Columns2 size={15} />
            并排
          </button>
          <button
            className={overlay ? 'active' : ''}
            onClick={() => {
              setOverlay(true);
              reset();
            }}
          >
            <SquareSplitHorizontal size={15} />
            叠加
          </button>
        </div>
        <IconButton title="交换两张图片" icon={ArrowLeftRight} onClick={() => setSwap(!swap)} />
      </div>
      <div
        className={'compare-stage' + (overlay ? ' overlap' : '')}
        onDoubleClick={reset}
        onWheel={(e) => adjust(e.deltaY < 0 ? 1.15 : 1 / 1.15)}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          const divider = overlay && (zoom === 1 || !!(e.target as Element).closest('.divider'));
          drag.current = { x: e.clientX - offset.x, y: e.clientY - offset.y, divider };
          e.currentTarget.setPointerCapture(e.pointerId);
          pan(e);
        }}
        onPointerMove={pan}
        onLostPointerCapture={() => {
          drag.current = null;
        }}
      >
        <div
          className="compare-half"
          key={left.id}
          style={{ clipPath: overlay ? 'inset(0 ' + (100 - split) + '% 0 0)' : undefined }}
        >
          <Picture item={left} transform={transform} />
        </div>
        <div
          className="compare-half"
          key={right.id}
          style={{ clipPath: overlay ? 'inset(0 0 0 ' + split + '%)' : undefined }}
        >
          <Picture item={right} transform={transform} />
        </div>
        {overlay && (
          <span className="divider" style={{ left: split + '%' }}>
            <GripVertical size={17} />
          </span>
        )}
      </div>
      <div className="preview-base">
        <span>
          {left.name}
          <small>
            {left.width} × {left.height} · {left.ext.toUpperCase()}
          </small>
        </span>
        <div className="zoom-controls">
          <IconButton title="同步缩小" icon={Minus} onClick={() => adjust(0.8)} />
          <button onClick={reset}>{Math.round(zoom * 100)}%</button>
          <IconButton title="同步放大" icon={Plus} onClick={() => adjust(1.25)} />
          <IconButton title="重置对比" icon={Maximize} onClick={reset} />
        </div>
        <span>
          {right.name}
          <small>
            {right.width} × {right.height} · {right.ext.toUpperCase()}
          </small>
        </span>
      </div>
    </dialog>
  );
}
