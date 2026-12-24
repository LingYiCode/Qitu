// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useState, memo } from 'react';
import { ReadQueue } from '../core/queue.ts';
import { previewNeighbors } from '../core/media.ts';
import { ImageOff } from 'lucide-react';
import type { Asset } from '../core/model.ts';
import type { Library } from '../storage/library.ts';

type UrlEntry = { users: number; promise: Promise<string>; loaded?: string };
const queue = new ReadQueue(8);
const caches = new WeakMap<Library, Map<string, UrlEntry>>();
const keyFor = (item: Asset, thumb: boolean) => (thumb ? 't' : 'o') + item.id;
function discard(entry: UrlEntry) {
  entry.promise.then((url) => URL.revokeObjectURL(url)).catch(() => {});
}
export function clearUrls(lib: Library) {
  const cache = caches.get(lib);
  if (cache) for (const entry of cache.values()) discard(entry);
  caches.delete(lib);
}
function acquire(lib: Library, item: Asset, thumb: boolean) {
  let cache = caches.get(lib);
  if (!cache) {
    cache = new Map();
    caches.set(lib, cache);
  }
  const key = keyFor(item, thumb);
  let entry = cache.get(key);
  if (!entry) {
    const load = () => lib.read(item, thumb).then((blob) => URL.createObjectURL(blob));
    const promise = thumb ? queue.run(() => !entry || entry.users > 0, load) : load();
    entry = { users: 0, promise };
    const current = entry;
    promise
      .then((url) => {
        current.loaded = url;
      })
      .catch(() => {
        if (cache.get(key) === current) cache.delete(key);
      });
  }
  cache.delete(key);
  entry.users++;
  cache.set(key, entry);
  const hold = entry;
  return {
    entry,
    release: () => {
      hold.users--;
      if (!thumb && !hold.users && cache.get(key) === hold) {
        cache.delete(key);
        discard(hold);
      }
      if (cache.size > 180) {
        for (const [k, candidate] of cache) {
          if (!candidate.users) {
            cache.delete(k);
            discard(candidate);
          }
          if (cache.size <= 160) break;
        }
      }
    },
  };
}
export function useMedia(lib: Library, item: Asset, thumb: boolean) {
  const key = keyFor(item, thumb);
  const [state, setState] = useState<{ key: string; url?: string; error?: boolean }>();
  useEffect(() => {
    const { entry, release } = acquire(lib, item, thumb);
    let alive = true;
    if (entry.loaded) setState({ key, url: entry.loaded });
    else
      entry.promise
        .then((url) => {
          if (alive) setState({ key, url });
        })
        .catch(() => {
          if (alive) setState({ key, error: true });
        });
    return () => {
      alive = false;
      release();
    };
  }, [lib, key]);
  if (state?.key === key) return state;
  const url = caches.get(lib)?.get(key)?.loaded;
  return url ? { key, url, error: false } : undefined;
}
// Wait for navigation to settle, then share the next two original URLs with useMedia.
export function useWarmPreviews(lib: Library, items: Asset[], index: number) {
  const previous = items[index - 1]?.id;
  const next = items[index + 1]?.id;
  useEffect(() => {
    const held: ReturnType<typeof acquire>[] = [];
    const images: HTMLImageElement[] = [];
    let active = true;
    const timer = window.setTimeout(() => {
      if (document.hidden) return;
      for (const item of previewNeighbors(items, index)) {
        const entry = acquire(lib, item, false);
        held.push(entry);
        void entry.entry.promise
          .then(async (url) => {
            if (!active) return;
            const image = new Image();
            images.push(image);
            image.decoding = 'async';
            image.src = url;
            await image.decode();
          })
          .catch(() => {});
      }
    }, 100);
    return () => {
      active = false;
      window.clearTimeout(timer);
      for (const image of images) image.removeAttribute('src');
      // Let useMedia on the newly selected file acquire its URL before releasing our hold.
      queueMicrotask(() => held.forEach((entry) => entry.release()));
    };
  }, [lib, previous, next]);
}

export const Thumbnail = memo(function Thumbnail({ lib, item }: { lib: Library; item: Asset }) {
  const state = useMedia(lib, item, true);
  const [broken, setBroken] = useState('');
  if (state?.error || broken === item.id)
    return (
      <span className="image-error" title="找不到缩略图">
        <ImageOff size={22} />
      </span>
    );
  return state?.url ? (
    <img
      src={state.url}
      alt={item.name}
      draggable={false}
      decoding="async"
      onError={() => setBroken(item.id)}
    />
  ) : null;
});
