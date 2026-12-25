// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useLayoutEffect, useState, type CSSProperties, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { isVideo, type Asset } from '../core/model.ts';
import type { Layout } from '../core/layout.ts';
import type { Library } from '../storage/library.ts';
import { isEditable } from './desk.ts';
import { Thumbnail, useMedia } from './media.tsx';

type Preview = { item: Asset; style: CSSProperties };

// Choose a side once per card. The preview never tracks individual pixels
// of pointer movement or changes the gallery's layout and scroll anchor.
function place(item: Asset, card: HTMLElement): CSSProperties {
  const r = (card.querySelector('.asset-thumb') ?? card).getBoundingClientRect();
  const edge = 10,
    gap = 12;
  const left = r.left - edge - gap,
    right = innerWidth - r.right - edge - gap;
  const above = r.top - edge - gap,
    below = innerHeight - r.bottom - edge - gap;
  const side = Math.max(left, right) >= 340;
  const maxW = Math.min(700, innerWidth - edge * 2, side ? Math.max(left, right) : Infinity);
  const maxH = Math.min(
    650,
    innerHeight * 0.8,
    !side && Math.max(above, below) >= 210 ? Math.max(above, below) : Infinity,
  );
  const scale = Math.min((maxW - 12) / item.width, (maxH - 39) / item.height);
  const width = Math.min(maxW, Math.max(224, Math.ceil(item.width * scale) + 12));
  const height = Math.min(maxH, Math.max(140, Math.ceil(item.height * scale) + 39));
  const x = side
    ? right >= left
      ? r.right + gap
      : r.left - width - gap
    : (r.left + r.right - width) / 2;
  const y = side
    ? (r.top + r.bottom - height) / 2
    : below >= above
      ? r.bottom + gap
      : r.top - height - gap;
  return {
    width,
    height,
    left: Math.round(Math.max(edge, Math.min(innerWidth - width - edge, x))),
    top: Math.round(Math.max(edge, Math.min(innerHeight - height - edge, y))),
    transformOrigin: side ? (right >= left ? 'left' : 'right') : below >= above ? 'top' : 'bottom',
  };
}

type PictureProps = { lib: Library; item: Asset };
function Original({ lib, item }: PictureProps) {
  const media = useMedia(lib, item, false);
  const [ready, setReady] = useState(false);
  return media?.url ? (
    <img
      alt=""
      src={media.url}
      decoding="async"
      className={'peek-original' + (ready ? ' ready' : '')}
      onLoad={() => setReady(true)}
      onError={() => setReady(false)}
    />
  ) : null;
}

function Picture({ lib, item }: PictureProps) {
  const [load, setLoad] = useState(false);
  useEffect(() => {
    // Match the preview neighbour decode budget. Animated, vector and large
    // originals keep their static thumbnail during a transient peek.
    if (
      !['jpg', 'jpeg', 'webp', 'avif', 'bmp', 'png'].includes(item.ext) ||
      item.width * item.height > 10_000_000 ||
      item.size > 12 * 1024 * 1024
    )
      return;
    const timer = window.setTimeout(() => setLoad(true), 180);
    return () => clearTimeout(timer);
  }, [item]);
  return (
    <div className="peek-picture checker">
      <Thumbnail lib={lib} item={item} />
      {load && <Original lib={lib} item={item} />}
    </div>
  );
}

export function Peek({
  lib,
  viewport,
  grid,
}: {
  lib: Library;
  viewport: RefObject<HTMLDivElement | null>;
  grid: Layout;
}) {
  const [preview, setPreview] = useState<Preview>();
  useLayoutEffect(() => {
    const box = viewport.current!;
    const controller = new AbortController();
    const { signal } = controller;
    let held = false,
      pressed = false;
    let active: HTMLElement | null = null;
    let title = '';
    function cardOf(target: EventTarget | null) {
      if (!(target instanceof Element) || !box.contains(target)) return null;
      return target.closest<HTMLElement>('.asset');
    }
    function show(card: HTMLElement | null) {
      if (card === active) return;
      // Suppress the native filename tooltip only while our copy is visible.
      if (active && !active.title) active.title = title;
      const item = card && lib.get(card.dataset.id!);
      if (!card || !item || isVideo(item.ext)) {
        active = null;
        setPreview(undefined);
        return;
      }
      active = card;
      title = card.title;
      card.removeAttribute('title');
      setPreview({ item, style: place(item, card) });
    }
    function end() {
      held = false;
      show(null);
    }
    function reset() {
      pressed = false;
      end();
    }
    const blocked = () =>
      document.hidden ||
      !!document.querySelector('dialog[open], .floating, .marquee, .drop-overlay');
    function keyDown(e: KeyboardEvent) {
      if (
        e.key.toLowerCase() !== 'z' ||
        e.ctrlKey ||
        e.metaKey ||
        e.altKey ||
        e.shiftKey ||
        e.isComposing
      ) {
        if (e.key === 'Escape' && (active || held)) e.preventDefault();
        end();
        return;
      }
      if (e.defaultPrevented || e.repeat || pressed || isEditable(e.target) || blocked()) return;
      held = true;
      e.preventDefault();
      show(box.querySelector<HTMLElement>('.asset:hover'));
    }
    window.addEventListener('keydown', keyDown, { capture: true, signal });
    window.addEventListener(
      'keyup',
      (e) => {
        if (held && (e.code === 'KeyZ' || e.key.toLowerCase() === 'z')) end();
      },
      { signal },
    );
    window.addEventListener(
      'pointerdown',
      (e) => {
        pressed = true;
        if (!(e.target instanceof Element && e.target.closest('.asset-peek'))) end();
      },
      { capture: true, signal },
    );
    window.addEventListener(
      'pointerup',
      () => {
        pressed = false;
      },
      { capture: true, signal },
    );
    window.addEventListener(
      'focusin',
      (e) => {
        if (!active || cardOf(e.target) !== active) end();
      },
      { signal },
    );
    for (const event of [
      'blur',
      'resize',
      'pointercancel',
      'dragstart',
      'dragend',
      'dragenter',
      'contextmenu',
      'compositionstart',
    ])
      window.addEventListener(event, reset, { signal });
    document.addEventListener('visibilitychange', reset, { signal });
    box.addEventListener('scroll', end, { passive: true, signal });
    box.addEventListener('wheel', end, { passive: true, signal });
    box.addEventListener(
      'pointerover',
      (e) => {
        if (held && !e.buttons && e.pointerType !== 'touch') show(cardOf(e.target));
      },
      { signal },
    );
    box.addEventListener(
      'pointerout',
      (e) => {
        if (!active) return;
        const next = cardOf(e.relatedTarget);
        if (next !== active) show(held ? next : null);
      },
      { signal },
    );
    box.addEventListener(
      'click',
      (e) => {
        if (!(e.target instanceof Element && e.target.closest('.asset-peek'))) return;
        e.stopPropagation();
        if (blocked()) return;
        const card = cardOf(e.target);
        held = false;
        show(card === active ? null : card);
      },
      { signal },
    );
    return () => {
      controller.abort();
      end();
    };
  }, [lib, viewport, grid]);
  if (!preview) return null;
  const { item, style } = preview;
  return createPortal(
    <div className="peek" role="tooltip" aria-label="图片速览" data-id={item.id} style={style}>
      <Picture key={item.id} lib={lib} item={item} />
      <div className="peek-caption">
        <b>
          {item.name}.{item.ext}
        </b>
        <small>
          {item.width} × {item.height}
        </small>
      </div>
    </div>,
    document.body,
  );
}
