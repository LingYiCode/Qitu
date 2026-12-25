// SPDX-License-Identifier: AGPL-3.0-only
import type { Asset } from './model.ts';
import { ReadQueue } from './queue.ts';

type Source = { read: (item: Asset, thumbnail: boolean) => Promise<Blob> };
type Entry = { users: number; blob: Promise<Blob>; url?: string };
const keyFor = (item: Asset, thumbnail: boolean) => (thumbnail ? 't' : 'o') + item.id;

function revoke(entry: Entry) {
  if (entry.url) URL.revokeObjectURL(entry.url);
  entry.url = undefined;
}

// The gallery paints from the Blob directly. Only <img> and <video> consumers
// need an object URL. Idle thumbnails retain a file handle, never a decoded bitmap.
export class MediaCache {
  private source: Source;
  private entries = new Map<string, Entry>();
  private thumbnails = new ReadQueue(8);
  private originals = new ReadQueue(3);

  constructor(source: Source) {
    this.source = source;
  }

  peek(item: Asset, thumbnail: boolean) {
    return this.entries.get(keyFor(item, thumbnail));
  }

  acquire(item: Asset, thumbnail: boolean) {
    const key = keyFor(item, thumbnail);
    let entry = this.entries.get(key);
    if (!entry) {
      const queue = thumbnail ? this.thumbnails : this.originals;
      const blob = queue.run(
        () => !entry || (entry.users > 0 && this.entries.get(key) === entry),
        () => this.source.read(item, thumbnail),
      );
      entry = { users: 0, blob };
      blob.catch(() => {
        if (this.entries.get(key) === entry) this.entries.delete(key);
      });
    }
    const held = entry;
    this.entries.delete(key);
    this.entries.set(key, held);
    held.users++;
    let active = true;
    return {
      blob: held.blob,
      url: async () => {
        const blob = await held.blob;
        if (!active || this.entries.get(key) !== held)
          throw new DOMException('素材已离开可见区域', 'AbortError');
        return (held.url ??= URL.createObjectURL(blob));
      },
      release: () => {
        if (!active) return;
        active = false;
        if (--held.users) return;
        // React cleans up the old selection before mounting the new one. A
        // neighbour may still claim this URL in the same effect flush.
        queueMicrotask(() => {
          if (held.users || this.entries.get(key) !== held) return;
          revoke(held);
          if (!thumbnail) this.entries.delete(key);
          if (this.entries.size > 128) {
            for (const [id, candidate] of this.entries) {
              if (candidate.users) continue;
              this.entries.delete(id);
              revoke(candidate);
              if (this.entries.size <= 112) break;
            }
          }
        });
      },
    };
  }

  clear() {
    for (const entry of this.entries.values()) revoke(entry);
    this.entries.clear();
  }
}

type Frame = { users: number; ready: Promise<ImageBitmap>; image?: ImageBitmap };
const frames = new WeakMap<Promise<Blob>, Frame>();
const decodes = new ReadQueue(4);

// Let the preview use a filmstrip frame synchronously on a key press. A bitmap
// belongs to the visible controls, separate from the longer-lived Blob cache.
export function acquireFrame(blob: Promise<Blob>) {
  let frame = frames.get(blob);
  if (!frame) {
    const ready = blob.then((data) =>
      decodes.run(
        () => !!frame?.users,
        async () => createImageBitmap(data),
      ),
    );
    const created: Frame = { ready, users: 0 };
    frame = created;
    frames.set(blob, created);
    ready.then(
      (image) => {
        if (created.users) created.image = image;
        else image.close();
      },
      () => {
        if (frames.get(blob) === created) frames.delete(blob);
      },
    );
  }
  const held = frame;
  held.users++;
  return {
    frame: held,
    release: () => {
      if (--held.users) return;
      if (frames.get(blob) === held) frames.delete(blob);
      held.image?.close();
    },
  };
}
