// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useRef, useState, type PointerEvent, type RefObject } from 'react';
import { intersecting, type Layout, type Rect } from '../core/layout.ts';
import { useDesk } from './desk.ts';

type Drag = {
  x: number;
  y: number;
  clientX: number;
  clientY: number;
  seed: string[];
  last: string[];
};
export function useMarquee(grid: Layout, surface: RefObject<HTMLDivElement | null>) {
  const { select, ids, items } = useDesk();
  const drag = useRef<Drag | null>(null);
  const [rect, setRect] = useState<Rect>();
  const frame = useRef(0);
  const stop = () => {
    drag.current = null;
    cancelAnimationFrame(frame.current);
    setRect(undefined);
  };
  useEffect(() => {
    stop();
    return () => cancelAnimationFrame(frame.current);
  }, [grid]);
  function update(viewport: HTMLDivElement, scroll: boolean) {
    const state = drag.current;
    if (!state || !surface.current) return;
    const area = viewport.getBoundingClientRect();
    const oldTop = viewport.scrollTop;
    if (scroll) {
      const dy = state.clientY < area.top + 24 ? -14 : state.clientY > area.bottom - 24 ? 14 : 0;
      if (dy) viewport.scrollTop += dy;
    }
    const bounds = surface.current.getBoundingClientRect();
    const endX = Math.max(0, Math.min(bounds.width, state.clientX - bounds.left));
    const endY = Math.max(0, Math.min(bounds.height, state.clientY - bounds.top));
    const left = Math.min(state.x, endX),
      top = Math.min(state.y, endY);
    const range = { left, top, width: Math.abs(state.x - endX), height: Math.abs(state.y - endY) };
    setRect(range);
    const result = [...state.seed, ...intersecting(grid, range).map((index) => items[index].id)];
    if (result.length !== state.last.length || result.some((v, i) => state.last[i] !== v)) {
      select(result);
      state.last = result;
    }
    if (scroll && oldTop !== viewport.scrollTop)
      frame.current = requestAnimationFrame(() => update(viewport, true));
  }
  const handlers = {
    onPointerDown(e: PointerEvent<HTMLDivElement>) {
      if (
        e.button !== 0 ||
        e.pointerType === 'touch' ||
        !items.length ||
        !surface.current ||
        (e.target !== e.currentTarget && e.target !== surface.current)
      )
        return;
      const bounds = surface.current.getBoundingClientRect();
      const seed = e.ctrlKey || e.metaKey || e.shiftKey ? [...ids] : [];
      drag.current = {
        x: Math.max(0, Math.min(bounds.width, e.clientX - bounds.left)),
        y: Math.max(0, Math.min(bounds.height, e.clientY - bounds.top)),
        clientX: e.clientX,
        clientY: e.clientY,
        seed,
        last: seed,
      };
      e.currentTarget.setPointerCapture(e.pointerId);
      if (!seed.length) select([]);
    },
    onPointerMove(e: PointerEvent<HTMLDivElement>) {
      if (!drag.current) return;
      const viewport = e.currentTarget;
      drag.current.clientX = e.clientX;
      drag.current.clientY = e.clientY;
      cancelAnimationFrame(frame.current);
      frame.current = requestAnimationFrame(() => update(viewport, true));
    },
    onPointerUp(e: PointerEvent<HTMLDivElement>) {
      if (!drag.current) return;
      drag.current.clientX = e.clientX;
      drag.current.clientY = e.clientY;
      update(e.currentTarget, false);
      stop();
    },
    onLostPointerCapture: stop,
    onPointerCancel: stop,
  };
  return { rect, handlers };
}
