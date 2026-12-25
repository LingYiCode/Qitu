// SPDX-License-Identifier: AGPL-3.0-only
import { useLayoutEffect, useRef, type RefObject } from 'react';
import type { Layout, View } from '../core/layout.ts';
import type { Asset } from '../core/model.ts';

const easing = 'cubic-bezier(.2,.75,.25,1)';

function play(node: HTMLElement, start: () => Animation[], scrollTop?: number) {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  if (reduced.matches || !node.animate) return;
  const animations = start();
  if (!animations.length) return;
  const listeners = new AbortController();
  const options = { signal: listeners.signal, passive: true, capture: true };
  function cancel() {
    listeners.abort();
    for (const animation of animations) animation.cancel();
  }
  // Only the gallery scrolls. Its anchor correction may dispatch a late
  // scroll event. Never force layout by reading scrollTop on preview changes.
  if (scrollTop !== undefined)
    node.addEventListener(
      'scroll',
      () => {
        if (node.scrollTop !== scrollTop) cancel();
      },
      options,
    );
  node.addEventListener('wheel', cancel, options);
  node.addEventListener('pointerdown', cancel, options);
  window.addEventListener('keydown', cancel, options);
  reduced.addEventListener('change', cancel, options);
  animations.at(-1)!.onfinish = () => listeners.abort();
  return cancel;
}

export function useGalleryMotion(
  viewport: RefObject<HTMLDivElement | null>,
  grid: Layout,
  items: Asset[],
  view: View,
  top: number,
) {
  const last = useRef({ grid, items, view, top });
  useLayoutEffect(() => {
    const box = viewport.current!;
    const before = last.current;
    const changed = before.view !== view && before.items === items && before.grid.height > 0;
    // Wait for the anchored virtual window to commit before measuring the final layout.
    if (changed && box.scrollTop !== top) return;
    last.current = { grid, items, view, top };
    if (!changed) return;
    const animate = () => {
      const animations: Animation[] = [];
      const height = box.clientHeight;
      const inset = box.querySelector<HTMLElement>('.gallery')!.offsetTop;
      const list = view === 'list' || before.view === 'list';
      for (const card of box.querySelectorAll<HTMLElement>('.asset')) {
        const index = Number(card.getAttribute('aria-posinset')) - 1;
        if (items[index]?.id !== card.dataset.id) continue;
        const a = before.grid.tile(index);
        const b = grid.tile(index);
        const from = a.y - before.top + inset;
        const to = b.y - top + inset;
        if (from >= height || from + a.h <= 0 || to >= height || to + b.h <= 0) continue;
        // FLIP using known layout coordinates. List rows travel vertically to keep text legible.
        const x = list ? b.x : a.x;
        const scale = list ? '' : ' scale(' + a.w / b.w + ',' + a.h / b.h + ')';
        const transform = 'translate(' + x + 'px,' + (b.y + from - to) + 'px)' + scale;
        animations.push(
          card.animate(
            [
              { transform, opacity: list ? 0.25 : 0.88 },
              { transform: card.style.transform, opacity: 1 },
            ],
            { id: 'gallery-flip', duration: 175, easing },
          ),
        );
      }
      return animations;
    };
    return play(box, animate, top);
  }, [grid, items, view, top]);
}

export function usePreviewMotion(
  area: RefObject<HTMLDivElement | null>,
  id: string,
  index: number,
) {
  const last = useRef<number>(undefined);
  useLayoutEffect(() => {
    const node = area.current!;
    const previous = last.current;
    last.current = index;
    const opening = previous === undefined;
    const transform = opening
      ? 'scale(.965)'
      : 'translateX(' + Math.sign(index - previous) * 8 + 'px)';
    return play(node, () => [
      node.animate(
        [
          { transform, opacity: opening ? 0.4 : 0.68 },
          { transform: 'none', opacity: 1 },
        ],
        { id: opening ? 'preview-open' : 'preview-switch', duration: opening ? 155 : 110, easing },
      ),
    ]);
  }, [id]);
}
