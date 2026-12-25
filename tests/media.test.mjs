// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolveObjectURL } from 'node:buffer';
import { test } from 'node:test';
import { acquireFrame, MediaCache } from '../src/core/media-cache.ts';
import { thumbnailSize } from '../src/core/media.ts';
import { sample } from './fixtures.mjs';

test('cover scaling respects both axes, DPR, thumbnail resolution and tiny originals', () => {
  const wide = { width: 1024, height: 512 };
  assert.equal(thumbnailSize(wide, 200, 110, 1), 256);
  assert.equal(thumbnailSize(wide, 200, 110, 2), 448);
  assert.equal(thumbnailSize(wide, 500, 400, 3), 512);
  assert.equal(thumbnailSize({ width: 512, height: 1024 }, 201, 100, 1), 448);
  assert.equal(thumbnailSize({ width: 161, height: 130 }, 300, 300, 2), 161);
});

test('a selection hands its original to a neighbour and a thumbnail shares one disk read', async () => {
  const reads = [];
  const cache = new MediaCache({
    async read(item, thumbnail) {
      reads.push(thumbnail);
      return new Blob([item.name]);
    },
  });
  const item = sample(1);
  const original = cache.acquire(item, false);
  const url = await original.url();
  original.release();
  const neighbour = cache.acquire(item, false);
  const tile = cache.acquire(item, true);
  const peek = cache.acquire(item, true);
  assert.equal(await neighbour.url(), url);
  assert.equal(await resolveObjectURL(url).text(), item.name);
  assert.equal(tile.blob, peek.blob);
  assert.deepEqual(reads, [false, true]);
  const preview = await peek.url();
  assert.notEqual(preview, url);
  tile.release();
  neighbour.release();
  await Promise.resolve();
  assert(!resolveObjectURL(url));
  assert(resolveObjectURL(preview));
  cache.clear();
  assert(!resolveObjectURL(preview));
  await assert.rejects(peek.url(), { name: 'AbortError' });
  peek.release();
});

test('switching libraries invalidates queued and late reads without blocking a retry', async () => {
  const gate = Promise.withResolvers();
  const calls = [];
  const cache = new MediaCache({
    async read(item) {
      calls.push(item.id);
      if (item.rating) throw Error('missing');
      return gate.promise;
    },
  });
  const handles = Array.from({ length: 30 }, (_, i) => cache.acquire(sample(i), true));
  const urls = Promise.allSettled(handles.map((handle) => handle.url()));
  assert.equal(calls.length, 8);
  cache.clear();
  gate.resolve(new Blob(['a']));
  for (const result of await urls) {
    assert.equal(result.status, 'rejected');
    assert.equal(result.reason.name, 'AbortError');
  }
  assert.equal(calls.length, 8);
  const failed = cache.acquire(sample(0, { rating: 1 }), true);
  await assert.rejects(failed.url(), /missing/);
  const next = cache.acquire(sample(0), true);
  assert.equal(await (await next.blob).text(), 'a');
  assert.equal(calls.length, 10);
  next.release();
});

test('a shared preview bitmap closes after its last owner, including late decodes', async (t) => {
  const gate = Promise.withResolvers();
  const started = Promise.withResolvers();
  let decodes = 0,
    closed = 0;
  const before = globalThis.createImageBitmap;
  t.after(() => {
    if (before) globalThis.createImageBitmap = before;
    else delete globalThis.createImageBitmap;
  });
  globalThis.createImageBitmap = async () => {
    if (++decodes === 2) {
      started.resolve();
      await gate.promise;
    }
    return {
      close() {
        closed++;
      },
    };
  };
  const blob = Promise.resolve(new Blob());
  const strip = acquireFrame(blob);
  const bitmap = await strip.frame.ready;
  const canvas = acquireFrame(blob);
  assert.equal(canvas.frame.image, bitmap);
  strip.release();
  assert.equal(closed, 0);
  canvas.release();
  assert.equal(closed, 1);
  const late = acquireFrame(blob);
  await started.promise;
  late.release();
  gate.resolve();
  await late.frame.ready;
  assert.equal(closed, 2);
  assert.equal(decodes, 2);
});
