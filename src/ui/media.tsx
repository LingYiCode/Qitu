// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useLayoutEffect, useRef, useState, memo, type RefObject } from 'react';
import { ImageOff } from 'lucide-react';
import { previewNeighbors, thumbnailSize } from '../core/media.ts';
import { acquireFrame, MediaCache } from '../core/media-cache.ts';
import { ReadQueue } from '../core/queue.ts';
import type { Asset } from '../core/model.ts';
import type { Library } from '../storage/library.ts';

const decodes = new ReadQueue(4);
// A thumbnail promise belongs to exactly one item in one library. Borrow the
// mounted gallery canvas for a cold preview without retaining a second bitmap.
const galleryFrames = new WeakMap<Promise<Blob>, HTMLCanvasElement>();
const caches = new WeakMap<Library, MediaCache>();
function mediaCache(lib: Library) {
  let cache = caches.get(lib);
  if (!cache) caches.set(lib, (cache = new MediaCache(lib)));
  return cache;
}
export function clearUrls(lib: Library) {
  caches.get(lib)?.clear();
  caches.delete(lib);
}

export type PendingRead = { id: string; released?: boolean; start?: () => void };

export function useMedia(
  lib: Library,
  item: Asset,
  thumb: boolean,
  pending?: RefObject<PendingRead | null>,
) {
  const key = (thumb ? 't' : 'o') + item.id;
  const [state, setState] = useState<{ key: string; url?: string; error?: boolean }>();
  const last = useRef(-Infinity);
  useEffect(() => {
    const cache = mediaCache(lib);
    let active = true;
    let release: (() => void) | undefined;
    const request = pending?.current?.id === item.id ? pending.current : null;
    let timer: number | undefined;
    function cancelDelay() {
      if (timer !== undefined) clearTimeout(timer);
      // A later repeat may already own the next item's request.
      if (request && pending?.current === request) pending.current = null;
    }
    function start() {
      cancelDelay();
      const handle = cache.acquire(item, thumb);
      release = handle.release;
      handle.url().then(
        (url) => {
          if (active) setState({ key, url });
        },
        () => {
          if (active) setState({ key, error: true });
        },
      );
    }
    // During key repeat, show the cached thumbnail immediately and skip
    // expensive decodes of intermediate originals. A single step is immediate.
    const now = performance.now();
    if (
      !thumb &&
      !request?.released &&
      now - last.current < 110 &&
      !cache.peek(item, false) &&
      item.width * item.height > 1000000
    ) {
      timer = window.setTimeout(start, 70);
      if (request) request.start = start;
    } else start();
    last.current = now;
    return () => {
      active = false;
      cancelDelay();
      release?.();
    };
  }, [lib, key]);
  // An unclaimed URL can be revoked between render and the effect above.
  // URLs held by the gallery or a prefetch are safe to show immediately.
  const entry = caches.get(lib)?.peek(item, thumb);
  if (entry?.users && entry.url) return { key, url: entry.url, error: false };
  if (state?.key === key && state.error) return state;
}

// Hand the last original directly to its new neighbour slot. Prefetch only the
// missing files after navigation settles. Forcing Image.decode() here pins
// full-resolution pixels in the browser even after their URLs are revoked.
export function useWarmPreviews(lib: Library, items: Asset[], index: number) {
  const previous = items[index - 1]?.id;
  const next = items[index + 1]?.id;
  useEffect(() => {
    if (document.hidden) return;
    const cache = mediaCache(lib);
    const releases: (() => void)[] = [];
    function retain(item: Asset) {
      const handle = cache.acquire(item, false);
      releases.push(handle.release);
      void handle.url().catch(() => {});
    }
    const pending: Asset[] = [];
    for (const item of previewNeighbors(items, index)) {
      if (cache.peek(item, false)) retain(item);
      else pending.push(item);
    }
    const timer = window.setTimeout(() => {
      if (!document.hidden) pending.forEach(retain);
    }, 100);
    return () => {
      clearTimeout(timer);
      releases.forEach((release) => release());
    };
  }, [lib, previous, next]);
}

type Props = { lib: Library; item: Asset; surface?: 'gallery' | 'strip' | 'inspector' | 'preview' };

function NativeThumbnail({ lib, item }: Props) {
  const { url, error } = useMedia(lib, item, true) ?? {};
  const [broken, setBroken] = useState('');
  if (error || broken === url)
    return (
      <span className="image-error" title="找不到缩略图">
        <ImageOff size={22} />
      </span>
    );
  return url ? (
    <img
      key={url}
      src={url}
      alt={item.name}
      draggable={false}
      decoding="async"
      onError={() => setBroken(url)}
    />
  ) : null;
}

function GalleryThumbnail({ lib, item }: Props) {
  const node = useRef<HTMLCanvasElement>(null);
  const [failed, setFailed] = useState(false);
  useLayoutEffect(() => {
    if (failed) return;
    const canvas = node.current!;
    const ctx = canvas.getContext('bitmaprenderer');
    if (!ctx) {
      setFailed(true);
      return;
    }
    const handle = mediaCache(lib).acquire(item, true);
    let target = 0;
    let alive = true;
    const observer = new ResizeObserver(([box]) => {
      const { width, height } = box.contentRect;
      if (!width || !height) return;
      const size = thumbnailSize(item, width, height, window.devicePixelRatio);
      if (size === target) return;
      target = size;
      const needed = () => alive && target === size;
      void handle.blob
        .then(async (blob) => {
          if (!needed()) return;
          const options: ImageBitmapOptions =
            size >= 512
              ? {}
              : item.width >= item.height
                ? { resizeWidth: size }
                : { resizeHeight: size };
          const bitmap = await decodes.run(needed, async () => createImageBitmap(blob, options));
          try {
            if (!needed()) return;
            canvas.width = bitmap.width;
            canvas.height = bitmap.height;
            ctx.transferFromImageBitmap(bitmap);
            canvas.dataset.ready = 'true';
            galleryFrames.set(handle.blob, canvas);
          } finally {
            bitmap.close();
          }
        })
        .catch(() => {
          if (needed()) setFailed(true);
        });
    });
    try {
      observer.observe(canvas, { box: 'device-pixel-content-box' });
    } catch {
      observer.observe(canvas);
    }
    return () => {
      alive = false;
      observer.disconnect();
      if (galleryFrames.get(handle.blob) === canvas) galleryFrames.delete(handle.blob);
      delete canvas.dataset.ready;
      handle.release();
      ctx.transferFromImageBitmap(null);
      canvas.width = canvas.height = 0;
    };
  }, [lib, item.id, failed]);
  if (failed) return <NativeThumbnail lib={lib} item={item} />;
  return <canvas ref={node} role="img" aria-label={item.name} />;
}
function PreviewThumbnail({ lib, item, surface }: Props) {
  const node = useRef<HTMLCanvasElement>(null);
  const [failed, setFailed] = useState(false);
  useLayoutEffect(() => {
    if (failed) return;
    const canvas = node.current!;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) {
      setFailed(true);
      return;
    }
    const handle = mediaCache(lib).acquire(item, true);
    const { frame, release } = acquireFrame(handle.blob);
    let active = true;
    const paint = (image: ImageBitmap | HTMLCanvasElement) => {
      if (!active) return;
      const scale =
        surface === 'strip'
          ? Math.min(1, (96 * devicePixelRatio) / Math.max(image.width, image.height))
          : 1;
      canvas.width = Math.max(1, Math.round(image.width * scale));
      canvas.height = Math.max(1, Math.round(image.height * scale));
      ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
      canvas.dataset.ready = 'true';
    };
    if (frame.image) paint(frame.image);
    else {
      if (surface === 'preview') {
        const source = galleryFrames.get(handle.blob);
        if (source?.width && source.height) {
          try {
            paint(source);
          } catch {
            // A lost bitmap context can still be replaced by the decoded frame.
          }
        }
      }
      frame.ready.then(paint).catch(() => {
        if (active) setFailed(true);
      });
    }
    return () => {
      active = false;
      release();
      handle.release();
      delete canvas.dataset.ready;
      canvas.width = canvas.height = 0;
    };
  }, [lib, item.id, surface, failed]);
  if (failed) return <NativeThumbnail lib={lib} item={item} />;
  return <canvas ref={node} role="img" aria-label={item.name} />;
}

export const Thumbnail = memo(function Thumbnail(props: Props) {
  const { item, surface } = props;
  if (!surface || item.width * item.height <= 16384 || typeof createImageBitmap !== 'function')
    return <NativeThumbnail {...props} />;
  return surface === 'gallery' ? <GalleryThumbnail {...props} /> : <PreviewThumbnail {...props} />;
});
