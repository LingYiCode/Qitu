// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { launchChromium } from './chromium.mjs';

const browser = await launchChromium();
try {
  const viewport = { width: 1440, height: 900 };
  const page = await browser.newPage({ viewport, offline: true });
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('request', (request) => {
    if (/^https?:/.test(request.url())) errors.push(request.url());
  });
  page.setDefaultTimeout(9000);
  await page.addInitScript(() => {
    Object.defineProperty(navigator.storage, 'getDirectory', { value: undefined });
    const read = IDBObjectStore.prototype.get;
    window.originalReads = [];
    IDBObjectStore.prototype.get = function (id) {
      if (this.name === 'originals') window.originalReads.push(id);
      return read.call(this, id);
    };
    if (sessionStorage.fallback === 'absent') window.createImageBitmap = undefined;
    if (sessionStorage.fallback === 'failed')
      window.createImageBitmap = async () => {
        throw Error('decode');
      };
  });
  await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
  await page.locator('.welcome').waitFor();
  await page.evaluate(async () => {
    const canvas = document.createElement('canvas');
    canvas.width = 1536;
    canvas.height = 1024;
    const ctx = canvas.getContext('2d');
    const transfer = new DataTransfer();
    for (let i = 0; i < 12; i++) {
      ctx.clearRect(0, 0, 1536, 1024);
      ctx.fillStyle = 'rgba(' + (100 + i * 10) + ',120,210,.5)';
      ctx.fillRect(0, 0, 1536, 1024);
      const blob = await new Promise((resolve) => canvas.toBlob(resolve));
      transfer.items.add(new File([blob], '透明图 ' + i + '.png', { type: 'image/png' }));
    }
    const input = document.querySelector('input[aria-label="选择文件"]');
    input.files = transfer.files;
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await page.waitForFunction(
    () =>
      document.querySelector('.item-count')?.textContent === '12' &&
      !document.querySelector('.progress-card'),
  );
  await page.reload();
  const tile = page.locator('.asset-thumb canvas[data-ready=true]').first();
  await tile.waitFor();
  const alpha = await tile.evaluate((source) => {
    const c = document.createElement('canvas');
    c.width = c.height = 1;
    const g = c.getContext('2d');
    g.drawImage(source, 0, 0, 1, 1);
    return g.getImageData(0, 0, 1, 1).data[3];
  });
  assert(Math.abs(alpha - 128) <= 2);
  const slider = page.getByRole('slider', { name: '缩略图大小' });
  await slider.press('Home');
  await page.waitForFunction(
    () => document.querySelector('.asset-thumb canvas[data-ready]')?.width <= 192,
  );
  const small = await tile.evaluate((el) => el.width);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width: 1366,
    height: 768,
    mobile: false,
    deviceScaleFactor: 2,
  });
  await page.waitForFunction(
    (small) => document.querySelector('.asset-thumb canvas[data-ready]')?.width > small,
    small,
  );
  await slider.press('End');
  await page.waitForFunction(
    () => document.querySelector('.asset-thumb canvas[data-ready]')?.width === 512,
  );
  assert.deepEqual(await page.evaluate(() => originalReads), []);
  const button = (name) => page.getByRole('button', { name });
  await button('收起详情').click();
  await button('切换到深色').click();
  const first = page.locator('.asset').first();
  // Capture the first commit, before either the filmstrip or the original can
  // finish decoding. Transparent fixtures have a different tint for each item.
  const expected = await first.locator('canvas[data-ready]').evaluate((source) => {
    const pixel = (canvas) => {
      const ctx = document.createElement('canvas').getContext('2d');
      ctx.drawImage(canvas, 0, 0, 1, 1);
      return [...ctx.getImageData(0, 0, 1, 1).data];
    };
    const sample = pixel(source);
    const observer = new MutationObserver(() => {
      const stage = document.querySelector('.preview-canvas');
      if (!stage) return;
      observer.disconnect();
      const frame = stage.querySelector('canvas[data-ready]');
      window.firstFrame = frame ? pixel(frame) : [];
    });
    observer.observe(document.body, { childList: true, subtree: true });
    window.copies = [];
    const draw = CanvasRenderingContext2D.prototype.drawImage;
    CanvasRenderingContext2D.prototype.drawImage = function (image, ...args) {
      if (image instanceof HTMLCanvasElement && image.closest('.asset-thumb')) {
        copies.push(image.closest('.asset').dataset.id);
        if (window.loseContext) throw new DOMException('lost', 'InvalidStateError');
      }
      return draw.call(this, image, ...args);
    };
    return sample;
  });
  await first.dblclick();
  assert.deepEqual(await page.evaluate(() => firstFrame), expected);
  await page.waitForFunction(
    () =>
      document.querySelector('.original')?.naturalWidth === 1536 &&
      document.querySelectorAll('.filmstrip canvas[data-ready]').length === 9 &&
      originalReads.length >= 2,
  );
  for (let i = 2; i <= 4; i++) {
    await page.keyboard.press('ArrowRight');
    await page.waitForFunction(
      (i) =>
        parseInt(document.querySelector('.preview-count').textContent) === i &&
        document.querySelector('.original')?.style.opacity === '1' &&
        originalReads.length >= i + 1,
      i,
    );
  }
  const reads = await page.evaluate(() => originalReads);
  assert.equal(reads.length, 5);
  assert.equal(new Set(reads).size, 5);
  await page.keyboard.press('Escape');
  await page.locator('.preview-canvas').waitFor({ state: 'detached' });
  await button('显示详情 (I)').click();
  await page.locator('.hero-thumb canvas[data-ready]').waitFor();
  await button('收起详情').click();
  await button('切换到浅色').click();
  const firstId = await first.getAttribute('data-id');
  assert.deepEqual(await page.evaluate(() => copies), [firstId]);
  await page.evaluate(() => (window.loseContext = true));
  await first.dblclick();
  await page.waitForFunction(() => document.querySelector('.original')?.naturalWidth === 1536);
  assert.deepEqual(await page.evaluate(() => copies), [firstId, firstId]);
  await page.keyboard.press('Escape');
  await page.reload();
  await first.locator('canvas[data-ready]').waitFor();
  await first.dblclick();
  await page.waitForFunction(() => originalReads.length === 2);
  // Hold both timers so a slow CI frame cannot impersonate an early key release.
  const trace = await page.evaluate(async () => {
    const later = window.setTimeout,
      cancel = window.clearTimeout;
    const pending = new Set();
    const states = [];
    const ids = [...document.querySelectorAll('.asset')].map((card) => card.dataset.id);
    window.setTimeout = (fn, ms, ...args) => {
      const id = later(fn, ms === 70 || ms === 100 ? 30000 : ms, ...args);
      if (ms === 70) pending.add(id);
      return id;
    };
    window.clearTimeout = (id) => {
      pending.delete(id);
      cancel(id);
    };
    const sample = () =>
      states.push([
        parseInt(document.querySelector('.preview-count')?.textContent) || 0,
        pending.size,
        originalReads.length,
      ]);
    const key = async (key, repeat = false) => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key, repeat }));
      await new Promise((resolve) => later(resolve, 0));
    };
    const up = (key, target = window) => target.dispatchEvent(new KeyboardEvent('keyup', { key }));
    await key('ArrowRight');
    await key('ArrowRight', true);
    await key('ArrowRight', true);
    up('ArrowLeft');
    up('z');
    sample();
    up('ArrowRight');
    up('ArrowRight');
    sample();
    await key('ArrowLeft');
    up('ArrowLeft');
    sample();
    await key('ArrowLeft', true);
    up('ArrowLeft');
    sample();
    await key('ArrowLeft', true);
    up('ArrowLeft', document.querySelector('input'));
    sample();
    await key('ArrowRight');
    await key('ArrowRight', true);
    window.dispatchEvent(new Event('blur'));
    up('ArrowRight');
    sample();
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', repeat: true }));
    up('ArrowRight');
    await new Promise((resolve) => later(resolve, 0));
    sample();
    await key('ArrowRight', true);
    await key('Escape');
    up('ArrowRight');
    sample();
    window.setTimeout = later;
    window.clearTimeout = cancel;
    return { states, reads: originalReads.map((id) => ids.indexOf(id) + 1) };
  });
  // Current position, pending 70ms timers, cumulative original reads.
  assert.deepEqual(trace.states, [
    [4, 1, 2], // Wrong direction and Z ignored.
    [4, 0, 3], // Releasing right twice reads once.
    [3, 1, 3], // Ordinary taps retain their delay.
    [2, 0, 4], // Releasing left.
    [1, 1, 4], // Editable field.
    [3, 1, 4], // Window blur.
    [4, 0, 5], // Released before the effect.
    [0, 0, 5], // Closed before releasing.
  ]);
  assert.deepEqual(trace.reads, [1, 2, 4, 2, 4]);
  for (const fallback of ['failed', 'absent']) {
    await page.evaluate((mode) => {
      sessionStorage.fallback = mode;
    }, fallback);
    await page.reload();
    await page.waitForFunction(
      () => document.querySelector('.asset-thumb img')?.naturalWidth === 512,
    );
    await page.locator('.asset').first().dblclick();
    await page.waitForFunction(() => document.querySelector('.original')?.naturalWidth === 1536);
    await page.keyboard.press('Escape');
  }
  // The last mode uses native images. Fit only a few cards in the viewport.
  await page.setViewportSize({ width: 320, height: 640 });
  await page.reload();
  await page.waitForFunction(
    () => document.querySelector('.asset[aria-posinset="1"] img')?.naturalWidth,
  );
  // Hold queued URL cleanup across a virtualized jump. Run it just as the
  // recycled thumbnail gets its src, before Chromium starts decoding it.
  await page.evaluate(() => {
    const queue = window.queueMicrotask,
      pending = [];
    window.imageFailures = 0;
    document.addEventListener('error', () => window.imageFailures++, true);
    const original = document.querySelector('.asset[aria-posinset="1"] img').src;
    const box = document.querySelector('.viewport');
    window.queueMicrotask = (fn) => pending.push(fn);
    box.scrollTop = box.scrollHeight;
    window.returnToStart = () => {
      window.queueMicrotask = queue;
      const proto = HTMLImageElement.prototype;
      const src = Object.getOwnPropertyDescriptor(proto, 'src');
      Object.defineProperty(proto, 'src', {
        ...src,
        set(url) {
          if (url === original) {
            Object.defineProperty(proto, 'src', src);
            window.releases = pending.length;
            pending.forEach((fn) => fn());
          }
          src.set.call(this, url);
        },
      });
      box.scrollTop = 0;
    };
  });
  await page.waitForFunction(
    () => document.querySelector('.asset[aria-posinset="12"] img')?.naturalWidth,
  );
  await page.evaluate(() => returnToStart());
  await page.waitForFunction(
    () =>
      window.releases &&
      (window.imageFailures ||
        document.querySelector('.asset[aria-posinset="1"] img')?.naturalWidth),
  );
  assert.equal(await page.evaluate(() => imageFailures), 0);
  assert.equal(await page.locator('.image-error').count(), 0);
  // A fresh but genuinely invalid blob must still show a read error.
  await page.evaluate(() => {
    const create = URL.createObjectURL;
    URL.createObjectURL = () => create(new Blob(['bad'], { type: 'image/png' }));
    const box = document.querySelector('.viewport');
    box.scrollTop = box.scrollHeight;
  });
  await page.locator('.asset[aria-posinset="12"] .image-error').waitFor();
  assert.deepEqual(errors, []);
  console.log('缩略图透明度、缩放、高分屏、相邻图复用、长按松键及缩略图回退和释放通过');
} finally {
  await browser.close();
}
