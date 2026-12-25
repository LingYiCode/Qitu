// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { once } from 'node:events';
import { Worker } from 'node:worker_threads';
import { createHash } from 'node:crypto';
import { build } from 'esbuild';
import { SearchIndex } from '../src/core/search.ts';
import { emptyFilters, newCatalog } from '../src/core/model.ts';
import { sample } from './fixtures.mjs';

// Exercise actual worker isolation, structured cloning, and transferable arrays.
// Image decoding is checked separately in the Playwright suite.
async function createWorker(t, path) {
  const { outputFiles } = await build({
    entryPoints: [path],
    bundle: true,
    write: false,
    minify: true,
    format: 'iife',
    platform: 'browser',
    target: 'es2022',
  });
  const bridge = `
    const { parentPort } = require('node:worker_threads');
    globalThis.self = {
      postMessage: (value, options) => parentPort.postMessage(value, options?.transfer),
    };
    globalThis.createImageBitmap = async () => { throw Error('unsupported test data'); };
    parentPort.on('message', data => self.onmessage({data}));
  `;
  const worker = new Worker(bridge + outputFiles[0].text, { eval: true });
  t.after(() => worker.terminate());
  return async (data, transfer) => {
    const answer = once(worker, 'message');
    worker.postMessage(data, transfer);
    let [message] = await answer;
    while (message && typeof message.progress === 'number')
      [message] = await once(worker, 'message');
    return message;
  };
}

test(
  'the import worker hashes a cloned file and remains usable after a decode error',
  { timeout: 8000 },
  async (t) => {
    const call = await createWorker(t, 'src/worker.ts');
    const content = '栖图 · test bytes';
    const file = new File([content], 'example.png');
    const expected = createHash('sha256').update(content).digest('hex');
    assert.deepEqual(await call({ action: 'hash', file }), { result: expected });
    assert.deepEqual(await call({ action: 'image', file }), { error: 'unsupported test data' });
    assert.deepEqual(await call({ action: 'hash', file }), { result: expected });
  },
);

test(
  'the name worker transfers arrays and returns the same ordering as the foreground',
  { timeout: 8000 },
  async (t) => {
    const call = await createWorker(t, 'src/order-worker.ts');
    const catalog = newCatalog();
    for (let n = 0; n < 5000; n++) {
      const item = sample(n, {
        name: (n % 3 ? '草图' : '参考') + ((n * 23) % 305),
        created: n % 11,
      });
      catalog.assets.set(item.id, item);
    }
    const entries = [...catalog.assets.values()];
    const index = new SearchIndex(entries);
    const baseline = new SearchIndex(entries);
    for (const desc of [true, false]) {
      assert(
        await index.prepareNames(desc, async (request) => {
          const pending = call(request, [request.dates.buffer]);
          assert.equal(request.dates.byteLength, 0);
          const order = await pending;
          assert(order instanceof Uint32Array);
          return order;
        }),
      );
      const options = { key: 'name', desc };
      assert.deepEqual(
        index.query(emptyFilters, catalog, options),
        baseline.query(emptyFilters, catalog, options),
      );
    }
  },
);

test(
  'scan worker transfers packed bytes and returns stable group indices',
  { timeout: 15000 },
  async (t) => {
    const { packImages } = await import('../src/core/scan.ts');
    const { toolchain, buildRust } = await import('../scripts/rust.mjs');
    const modules = [null];
    if (process.env.QITU_REQUIRE_RUST || (await toolchain()))
      modules.push(new WebAssembly.Module(await buildRust(true)));
    const call = await createWorker(t, 'src/scan-worker.ts');
    for (const module of modules) {
      const { data } = await packImages(
        [sample(5), sample(6, { height: 1200 }), sample(7)],
        new AbortController().signal,
      );
      const reply = call({ data, module, sensitivity: 'balanced' }, [data]);
      assert.equal(data.byteLength, 0);
      const result = await reply;
      assert.deepEqual(result.roots, new Uint32Array([0, 1, 0]));
    }
    const response = await call(
      { module: null, data: new ArrayBuffer(5), sensitivity: 'loose' },
      [],
    );
    assert.match(response.error, /参数无效/);
  },
);
