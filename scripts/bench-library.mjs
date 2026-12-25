// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { launchChromium } from '../tests/chromium.mjs';

const [photos = 32, records = 100000] = process.argv.slice(2).map(Number);
if (
  !Number.isInteger(photos) ||
  photos < 1 ||
  photos > 32 ||
  !Number.isInteger(records) ||
  records < 8192 ||
  records > 100000 ||
  process.argv.length > 4
)
  throw new Error('用法 npm run bench:library -- [JPEG 数 1–32] [元数据条数 8192–100000]');
const url = pathToFileURL(resolve('dist/Qitu.html')).href;
const browser = await launchChromium();

// Each workload gets a fresh temporary browser context, including IndexedDB.
async function isolated(label, task) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, offline: true });
  page.setDefaultTimeout(60000);
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (msg) => {
    if (msg.type() === 'error') errors.push(msg.text());
  });
  page.on('request', (r) => {
    if (/^https?:/.test(r.url())) errors.push(r.url());
  });
  let timer;
  try {
    await page.addInitScript(() => {
      window.firstThumbnail = () => {
        const img = document.querySelector('.asset-thumb :is(img,canvas[data-ready="true"])');
        return (
          (img instanceof HTMLImageElement ? img.naturalWidth : img?.width) &&
          img.checkVisibility({ checkOpacity: true })
        );
      };
    });
    await page.goto(url);
    await page.locator('.welcome').waitFor();
    const engine = await page.locator('meta[name=qitu-engine]').getAttribute('content');
    const backend = await page.evaluate(() => {
      if (document.querySelector('.banner.warning')) return null;
      try {
        return localStorage.getItem('qitu.browser.storage');
      } catch {
        return null;
      }
    });
    if (!backend || (task === metadata && backend !== 'indexeddb')) {
      console.log(
        label,
        backend
          ? '跳过，file:// 使用 OPFS，没有 IndexedDB 分页缓存。'
          : '跳过，无法确认浏览器持久存储可用。',
      );
    } else {
      const timeout = new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error(label + ' 超过 180 秒')), 180000);
      });
      console.log(
        label,
        backend,
        engine,
        JSON.stringify(await Promise.race([task(page), timeout])),
      );
    }
    assert.deepEqual(errors, []);
  } finally {
    clearTimeout(timer);
    await page.close();
  }
}

async function jpeg(page) {
  return page.evaluate(async (n) => {
    const canvas = document.createElement('canvas');
    const w = (canvas.width = 4032),
      h = (canvas.height = 3024);
    const g = canvas.getContext('2d', { willReadFrequently: true });
    const tile = document.createElement('canvas');
    tile.width = tile.height = 512;
    const source = tile.getContext('2d');
    const noise = source.createImageData(512, 512);
    let seed = 14926;
    const random = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
    for (let i = 0; i < noise.data.length; i += 4) {
      const v = 65 + Math.floor(random() * 160);
      noise.data.set([v, v * 0.94, v * 0.72, 255], i);
    }
    source.putImageData(noise, 0, 0);
    const pattern = g.createPattern(tile, 'repeat');
    const data = new DataTransfer();
    let bytes = 0;
    for (let i = 0; i < n; i++) {
      g.fillStyle = pattern;
      g.fillRect(0, 0, w, h);
      const gradient = g.createLinearGradient(0, 0, w, h);
      gradient.addColorStop(0, 'hsl(' + ((i * 11) % 360) + ' 68% 45% / 85%)');
      gradient.addColorStop(1, 'hsl(' + ((i * 17) % 360) + ' 95% 62% / 68%)');
      g.fillStyle = gradient;
      g.fillRect(0, 0, w, h);
      for (let k = 0; k < 23; k++) {
        g.fillStyle = 'hsl(' + Math.floor(random() * 360) + ' 63% 57% / 45%)';
        g.beginPath();
        g.arc(random() * w, random() * h, random() * 550, 0, 2 * Math.PI);
        g.fill();
      }
      g.fillStyle = 'white';
      g.font = 'bold 314px sans-serif';
      g.fillText('Qitu ' + (i + 1), 380, 1470);
      const blob = await new Promise((done) => canvas.toBlob(done, 'image/jpeg', 0.92));
      if (!blob) throw new Error('无法生成 JPEG');
      bytes += blob.size;
      data.items.add(new File([blob], '设计稿-' + i + '.jpg', { type: blob.type }));
    }
    canvas.width = canvas.height = 0;
    const input = document.querySelector('input[aria-label="选择文件"]');
    const frame = () => new Promise((done) => requestAnimationFrame(done));
    await frame();
    const start = performance.now(),
      gaps = [];
    let previous = start,
      firstThumbMs;
    input.files = data.files;
    input.dispatchEvent(new Event('change', { bubbles: true }));
    for (;;) {
      await frame();
      const now = performance.now();
      gaps.push(now - previous);
      previous = now;
      if (!firstThumbMs && window.firstThumbnail()) firstThumbMs = Math.round(now - start);
      const count = Number(document.querySelector('.item-count')?.textContent);
      if (count === n && firstThumbMs && !document.querySelector('.progress-card')) break;
      if (now - start > 90000) throw new Error('导入超时，已显示 ' + count + ' 项');
    }
    gaps.sort((a, b) => a - b);
    const percentile = (p) => Number(gaps[Math.ceil(gaps.length * p) - 1].toFixed(1));
    return {
      count: n,
      totalMiB: Number((bytes / 1048576).toFixed(1)),
      firstThumbMs,
      totalMs: Math.round(previous - start),
      frames: gaps.length,
      frameP50Ms: percentile(0.5),
      frameP95Ms: percentile(0.95),
      frameMaxMs: percentile(1),
      framesOver50Ms: gaps.filter((x) => x > 50).length,
    };
  }, photos);
}

// Insert legacy rows directly. Only the newest 1500 have generated originals
// and thumbnails. This measures startup, not import throughput or disk size.
async function seedRows(n) {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open('qitu-browser-library');
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  try {
    const canvas = document.createElement('canvas');
    canvas.width = 320;
    canvas.height = 200;
    const g = canvas.getContext('2d');
    const images = [];
    for (let i = 0; i < 16; i++) {
      g.fillStyle = 'hsl(' + ((i * 39) % 360) + ' 92% 67%)';
      g.fillRect(0, 0, 320, 200);
      g.font = 'bold 31px sans-serif';
      g.fillStyle = '#48347a';
      g.fillText('栖图 ' + i, 33, 122);
      images.push(await new Promise((done) => canvas.toBlob(done)));
    }
    const folders = Array.from({ length: 2000 }, (_, i) => ({
      id: 'f' + i,
      parent: i % 5 ? 'f' + (i - (i % 5)) : '',
      name: ['系列', '户外', '日落', '夜景', '森林'][i % 5] + ' ' + i,
    }));
    const names = [
      '自然山水',
      '室内光效',
      '建筑摄影',
      '复古排版',
      '文化海报',
      '装帧设计',
      '展台',
      '材质',
      '家居',
      '插画',
    ];
    for (let b = 0; b < n; b += 1000) {
      const tx = db.transaction(['assets', 'metadata', 'thumbnails', 'originals'], 'readwrite');
      const done = new Promise((resolve, reject) => {
        tx.oncomplete = resolve;
        tx.onabort = () => reject(tx.error);
      });
      if (b === 0) {
        const meta = tx.objectStore('metadata');
        meta.put({ revision: 1, count: n, id: 'benchmark' }, 'header');
        meta.put(folders, 'folders');
      }
      for (let i = b; i < Math.min(n, b + 1000); i++) {
        const id = i.toString(16).padStart(64, '0');
        const blob = images[i % images.length];
        tx.objectStore('assets').put({
          id,
          name: names[i % 10] + ' · ' + i,
          ext: 'png',
          width: 320,
          height: 200,
          fingerprint: id.slice(-16),
          created: 1700000000000 + i,
          modified: 1700000000000 + i,
          duration: 0,
          removed: 0,
          size: blob.size,
          favorite: i % 3 === 1,
          rating: i % 6,
          note: '书籍 ' + (i % 9),
          source: '',
          colors: ['#443424', '#247589'],
          tags: ['色彩' + (i % 5000), '景物' + (i % 12)],
          folders: ['f' + (i % folders.length)],
        });
        if (i >= n - 1500) {
          tx.objectStore('originals').put(blob, id);
          tx.objectStore('thumbnails').put(blob, id);
        }
      }
      await done;
    }
  } finally {
    db.close();
  }
}

async function metadata(page) {
  await page.evaluate(seedRows, records);
  // Track actual reads so a silent row-store fallback never counts as a hit.
  await page.addInitScript(() => {
    const stats = (window.measure = { assets: 0, metadata: 0 });
    const getAll = IDBObjectStore.prototype.getAll;
    IDBObjectStore.prototype.getAll = function (...args) {
      if (this.name in stats) stats[this.name]++;
      return getAll.apply(this, args);
    };
    const transaction = IDBDatabase.prototype.transaction;
    IDBDatabase.prototype.transaction = function (...args) {
      const tx = transaction.apply(this, args);
      if (
        this.name === 'qitu-browser-library' &&
        tx.mode === 'readwrite' &&
        tx.objectStoreNames.contains('assets')
      ) {
        const start = performance.now();
        tx.addEventListener('complete', () => {
          stats.readyMs = Math.round(performance.now());
          stats.buildMs = Math.round(performance.now() - start);
        });
        tx.addEventListener('abort', () => (stats.error = tx.error?.message || '缓存写入中止'));
      }
      return tx;
    };
  });
  const open = async (cached) => {
    await page.reload();
    const result = await page.waitForFunction((n) => {
      const count = document.querySelector('.item-count')?.textContent.replaceAll(',', '');
      if (Number(count) === n && window.firstThumbnail())
        return { ...window.measure, ms: Math.round(performance.now()) };
    }, records);
    const { assets, metadata, ms } = await result.jsonValue();
    assert(
      cached ? metadata > 0 && assets === 0 : assets > 0,
      '实际读取路径不符，行表 ' + assets + ' 次，分页 ' + metadata + ' 次',
    );
    return ms;
  };
  const coldMs = await open(false);
  await page.waitForFunction(() => window.measure.readyMs || window.measure.error);
  const { readyMs, buildMs, error } = await page.evaluate(() => window.measure);
  if (error) throw new Error(error);
  const reloadMs = [];
  for (let i = 0; i < 3; i++) reloadMs.push(await open(true));
  return {
    records,
    coldMs,
    cacheBuildMs: buildMs,
    cacheReadyMs: readyMs,
    reloadMs,
    medianMs: [...reloadMs].sort((a, b) => a - b)[1],
  };
}

try {
  console.log('Chromium', browser.version(), '· file:// · 1440 × 900 · 离线合成样本，生成耗时另计');
  await isolated('4032 × 3024 JPEG', jpeg);
  await isolated('合成元数据（2000 个目录，前 1500 条含图）', metadata);
} finally {
  await browser.close();
}
