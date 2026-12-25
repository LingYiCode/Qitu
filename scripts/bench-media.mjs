// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { launchChromium } from '../tests/chromium.mjs';

// All 640 records have generated thumbnails. Only preview targets need original JPEGs.
async function seed() {
  const db = await new Promise((r, j) => {
    const q = indexedDB.open('qitu-browser-library');
    q.onsuccess = () => r(q.result);
    q.onerror = () => j(q.error);
  });
  try {
    const canvas = document.createElement('canvas');
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    const draw = async (width, i, type) => {
      canvas.width = width;
      canvas.height = (width * 3) / 4;
      const g = ctx.createLinearGradient(0, 0, width, canvas.height);
      g.addColorStop(0, 'hsl(' + i * 13 + ' 60% 56%)');
      g.addColorStop(1, 'hsl(' + i * 19 + ' 72% 30%)');
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, width, canvas.height);
      ctx.fillStyle = '#fff';
      ctx.font = 'bold ' + width / 7 + 'px sans-serif';
      ctx.fillText('Qitu ' + i, width / 6, width / 2);
      return new Promise((r) => canvas.toBlob(r, type, 0.9));
    };
    const thumbs = [],
      originals = [];
    for (let i = 0; i < 16; i++) thumbs.push(await draw(512, i, 'image/webp'));
    for (let i = 0; i < 68; i++) originals.push(await draw(i < 32 ? 2304 : 4032, i, 'image/jpeg'));
    canvas.width = canvas.height = 0;
    const tx = db.transaction(['metadata', 'assets', 'originals', 'thumbnails'], 'readwrite');
    const done = new Promise((r, j) => {
      tx.oncomplete = r;
      tx.onabort = () => j(tx.error);
    });
    tx.objectStore('metadata').put({ id: 'bench-media', count: 640, revision: 1 }, 'header');
    for (let i = 0; i < 640; i++) {
      const id = i.toString(16).padStart(64, '0');
      const width = i < 32 ? 2304 : 4032;
      const created = 1700000000000 - i;
      tx.objectStore('assets').put({
        id,
        name: 'Qitu ' + i,
        ext: 'jpg',
        width,
        height: (width * 3) / 4,
        created,
        modified: created,
        size: originals[i]?.size ?? 1,
        duration: 0,
        rating: 0,
        favorite: false,
        note: '',
        source: '',
        removed: 0,
        colors: ['#886633'],
        tags: [],
        folders: [],
        fingerprint: id.slice(-16),
      });
      tx.objectStore('thumbnails').put(thumbs[i % 16], id);
      if (originals[i]) tx.objectStore('originals').put(originals[i], id);
    }
    await done;
  } finally {
    db.close();
  }
}

function monitor() {
  const create = URL.createObjectURL,
    revoke = URL.revokeObjectURL,
    get = IDBObjectStore.prototype.get;
  const live = new Map();
  const peak = { originals: 0, thumbnails: 0 };
  const reads = { originals: [], thumbnails: [] };
  const count = (kind) => [...live.values()].filter((t) => t === kind).length;
  const source = new WeakMap();
  IDBObjectStore.prototype.get = function (key) {
    const q = get.call(this, key);
    if (Object.hasOwn(reads, this.name)) {
      reads[this.name].push(key);
      q.addEventListener('success', () => {
        if (q.result) source.set(q.result, this.name);
      });
    }
    return q;
  };
  URL.createObjectURL = (blob) => {
    const url = create(blob);
    const type = source.get(blob);
    if (type) {
      live.set(url, type);
      peak[type] = Math.max(peak[type], count(type));
    }
    return url;
  };
  URL.revokeObjectURL = (url) => {
    live.delete(url);
    revoke(url);
  };
  const decode = HTMLImageElement.prototype.decode;
  let decodes = 0;
  HTMLImageElement.prototype.decode = function () {
    if (live.get(this.src) === 'originals') decodes++;
    return decode.call(this);
  };
  let last = performance.now(),
    maxGap = 0;
  const tick = () => {
    const now = performance.now();
    maxGap = Math.max(maxGap, now - last);
    last = now;
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  window.meter = () => {
    const value = { peak: { ...peak }, manualDecodes: decodes, maxGapMs: Math.round(maxGap) };
    for (const kind in reads) {
      value[kind] = {
        live: count(kind),
        reads: reads[kind].length,
        unique: new Set(reads[kind]).size,
      };
      peak[kind] = count(kind);
      reads[kind] = [];
    }
    maxGap = decodes = 0;
    return value;
  };
}

const browser = await launchChromium();
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, offline: true });
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('request', (r) => {
    if (/^https?:/.test(r.url())) errors.push(r.url());
  });
  await page.addInitScript(() =>
    Object.defineProperty(navigator.storage, 'getDirectory', { value: undefined }),
  );
  await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
  await page.locator('.welcome').waitFor();
  assert.equal(
    await page.evaluate(() => localStorage.getItem('qitu.browser.storage')),
    'indexeddb',
  );
  await page.evaluate(seed);
  await page.addInitScript(monitor);
  await page.reload();
  const cdp = await page.context().newCDPSession(page);
  // PSS includes native image caches. V8 heap usage alone excludes them.
  const global = await browser.newBrowserCDPSession();
  const { processInfo } = await global.send('SystemInfo.getProcessInfo');
  const renderers = processInfo.filter((row) => row.type === 'renderer');
  async function rendererPss() {
    if (process.platform !== 'linux') return;
    let kib = 0;
    for (const { id } of renderers) {
      const raw = await readFile('/proc/' + id + '/smaps_rollup', 'utf8').catch(() => '');
      kib += Number(/^Pss:\s+(\d+)/m.exec(raw)?.[1] ?? 0);
    }
    if (kib) return Math.round(kib / 1024);
  }
  async function sample(stage, extra = {}) {
    const meter = await page.evaluate(() => window.meter());
    const { usedSize } = await cdp.send('Runtime.getHeapUsage');
    console.log(
      stage,
      JSON.stringify({
        ...extra,
        ...meter,
        jsMiB: +(usedSize / 1048576).toFixed(1),
        rendererPssMiB: await rendererPss(),
      }),
    );
    return meter;
  }
  const visible = (i) =>
    page.waitForFunction((i) => {
      const image = document.querySelector('.preview-canvas .original');
      return image?.alt === 'Qitu ' + i && image.naturalWidth && image.style.opacity === '1';
    }, i);
  await page.waitForFunction(
    () =>
      document.querySelector('.asset-thumb canvas[data-ready=true]')?.width ||
      document.querySelector('.asset img')?.naturalWidth,
  );
  await page.locator('.asset').first().dblclick();
  await visible(0);
  await page.waitForTimeout(180);
  await sample('打开');
  async function walk(from, to, interval) {
    const start = performance.now();
    let last;
    for (let i = from + 1; i <= to; i++) {
      last = performance.now();
      await page.keyboard.press('ArrowRight');
      if (interval > 100) await visible(i);
      if (i < to) await page.waitForTimeout(interval);
    }

    await visible(to);
    const shown = performance.now();
    await page.waitForTimeout(180);
    await sample(from + '→' + to, {
      elapsedMs: Math.round(shown - start),
      lastVisibleMs: Math.round(shown - last),
    });
  }
  await walk(0, 16, 150);
  await walk(16, 32, 24);
  await walk(32, 64, 24);
  // Repeated down events without a keyup model holding the navigation key.
  for (let i = 63; i >= 32; i--) {
    await page.keyboard.down('ArrowLeft');
    if (i > 32) await page.waitForTimeout(24);
  }
  // Measure from issuing keyup until Playwright observes the matching visible original.
  const released = performance.now();
  await page.keyboard.up('ArrowLeft');
  await visible(32);
  const releaseToVisibleMs = Math.round(performance.now() - released);
  await page.waitForTimeout(180);
  await sample('长按 64→32', { releaseToVisibleMs });
  await page.keyboard.press('Escape');
  await page.locator('.preview-canvas').waitFor({ state: 'detached' });
  const closed = await sample('关闭预览');
  assert.equal(closed.originals.live, 0);
  await page.evaluate(async () => {
    const v = document.querySelector('.viewport');
    for (let i = 0; i < 130; i++) {
      v.scrollTop = ((v.scrollHeight - v.clientHeight) * i) / 129;
      await new Promise(requestAnimationFrame);
    }
  });
  await page.waitForFunction(() =>
    [...document.querySelectorAll('.asset')].every(
      (el) =>
        el.querySelector('canvas[data-ready=true]')?.width || el.querySelector('img')?.naturalWidth,
    ),
  );
  await page.waitForTimeout(180);
  await sample('滚动到底');
  await cdp.send('HeapProfiler.collectGarbage');
  await sample('滚动后回收');
  await page.getByTitle('切换或备份素材库').click();
  await page.getByText('探索示例库', { exact: true }).click();
  await page.waitForFunction(() => document.querySelector('.item-count')?.textContent === '16');
  await page.waitForTimeout(200);
  await cdp.send('HeapProfiler.collectGarbage');
  const switched = await sample('切入示例库');
  assert.equal(switched.thumbnails.live + switched.originals.live, 0);
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
