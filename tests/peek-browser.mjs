// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { launchChromium } from './chromium.mjs';

const browser = await launchChromium();
try {
  const page = await browser.newPage({
    offline: true,
    viewport: { width: 1440, height: 900 },
    reducedMotion: 'no-preference',
  });
  page.setDefaultTimeout(7000);
  const issues = [];
  page.on('pageerror', (e) => issues.push(e.message));
  page.on('request', (r) => {
    if (/^https?:/.test(r.url())) issues.push(r.url());
  });
  await page.addInitScript(() => {
    Object.defineProperty(navigator.storage, 'getDirectory', { value: undefined });
    window.originalReads = [];
    window.thumbnailReads = [];
    window.reveals = 0;
    document.addEventListener('animationstart', (e) => {
      if (e.animationName === 'peek-in') window.reveals++;
    });
    const read = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key) {
      if (this.name === 'originals') window.originalReads.push(key);
      if (this.name === 'thumbnails') window.thumbnailReads.push(key);
      return read.call(this, key);
    };
  });
  await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
  await page.locator('.welcome').waitFor();
  // Disposable database with independently identifiable thumbnails and originals.
  await page.evaluate(async () => {
    const db = await new Promise((resolve, reject) => {
      const r = indexedDB.open('qitu-browser-library');
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    });
    const files = await Promise.all(
      [0, 1].map(async (i) => {
        const c = document.createElement('canvas');
        c.width = i ? 800 : 1200;
        c.height = i ? 1200 : 800;
        const g = c.getContext('2d');
        g.fillStyle = i ? '#f5dbb5' : '#accbd2';
        g.fillRect(0, 0, c.width, c.height);
        g.fillStyle = i ? '#dd5957' : '#ffd779';
        g.beginPath();
        g.arc(c.width * 0.42, c.height * 0.35, 180, 0, Math.PI * 2);
        g.fill();
        for (let j = 0; j < 4; j++) {
          g.fillStyle = ['#559192', '#21666b', '#10595f', '#164853'][j];
          g.beginPath();
          g.moveTo(0, c.height);
          g.lineTo(0, c.height * (0.58 + 0.11 * j));
          g.quadraticCurveTo(
            c.width * 0.52,
            c.height * (j * 0.32),
            c.width,
            c.height * (0.64 + 0.06 * j),
          );
          g.lineTo(c.width, c.height);
          g.fill();
        }
        const thumb = document.createElement('canvas');
        thumb.width = c.width / 5;
        thumb.height = c.height / 5;
        thumb.getContext('2d').drawImage(c, 0, 0, thumb.width, thumb.height);
        return {
          original: await new Promise((r) => c.toBlob(r)),
          thumb: await new Promise((r) => thumb.toBlob(r)),
        };
      }),
    );
    const tx = db.transaction(['metadata', 'assets', 'thumbnails', 'originals'], 'readwrite');
    const done = new Promise((resolve, reject) => {
      tx.oncomplete = resolve;
      tx.onabort = () => reject(tx.error);
    });
    tx.objectStore('metadata').put({ revision: 1, count: 36, id: 'peek' }, 'header');
    for (let i = 0; i < 36; i++) {
      const { original, thumb } = files[i % 2];
      const id = i.toString(16).padStart(64, '0');
      tx.objectStore('assets').put({
        id,
        name: 'z-山色 ' + i,
        ext: i === 2 ? 'webm' : 'png',
        width: i === 3 ? 20000 : i % 2 ? 800 : 1200,
        height: i % 2 ? 1200 : 800,
        size: i === 5 ? 14 * 1024 * 1024 : original.size,
        fingerprint: id.slice(-16),
        rating: 0,
        favorite: false,
        duration: 0,
        colors: ['#559192'],
        created: 100 - i,
        modified: 100 - i,
        removed: 0,
        note: '',
        source: '',
        tags: [],
        folders: [],
      });
      tx.objectStore('thumbnails').put(thumb, id);
      if (i !== 4) tx.objectStore('originals').put(original, id);
    }
    await done;
    db.close();
  });
  await page.reload();
  const button = (name) => page.getByRole('button', { name, exact: true });
  const card = (i) => page.getByRole('option', { name: 'z-山色 ' + i, exact: true });
  const peek = page.locator('.peek');
  const showing = (i) => page.locator('.peek[data-id="' + i.toString(16).padStart(64, '0') + '"]');
  const hidden = () => peek.waitFor({ state: 'detached' });
  const reads = () => page.evaluate(() => window.originalReads.map((id) => parseInt(id, 16)));
  const viewport = page.locator('.viewport');
  const state = () =>
    page.evaluate(() => [
      document.querySelector('.viewport').scrollTop,
      ...Array.from(document.querySelectorAll('.asset.selected'), (e) => e.dataset.id),
    ]);
  const contained = () =>
    peek.evaluate((el) => {
      const b = el.getBoundingClientRect();
      return (
        b.left >= 0 &&
        b.right <= innerWidth &&
        b.top >= 0 &&
        b.bottom <= innerHeight &&
        getComputedStyle(el).pointerEvents === 'none' &&
        getComputedStyle(el.querySelector('img')).objectFit === 'contain'
      );
    });
  await card(0).click();
  const before = await state();
  await card(1).hover();
  await page.keyboard.down('z');
  await showing(1).waitFor();
  const thumb = peek.locator('.peek-picture img').first();
  const tile = card(1).locator('.asset-thumb canvas[data-ready="true"]');
  const corner = (image) => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0, 1, 1, 0, 0, 1, 1);
    return Array.from(context.getImageData(0, 0, 1, 1).data);
  };
  await thumb.evaluate((img) => img.decode());
  assert.deepEqual(
    await thumb.evaluate((img) => [img.naturalWidth, img.naturalHeight]),
    [160, 240],
  );
  assert.deepEqual(await thumb.evaluate(corner), [245, 219, 181, 255]);
  assert.deepEqual(await tile.evaluate(corner), await thumb.evaluate(corner));
  assert.equal(
    await page.evaluate(() => thumbnailReads.filter((id) => parseInt(id, 16) === 1).length),
    1,
  );
  const full = peek.locator('.peek-original.ready');
  await full.waitFor();
  assert.equal(await full.evaluate((img) => img.naturalWidth), 800);
  assert(await contained());
  assert.deepEqual(await reads(), [1]);
  const rect = await card(1).boundingBox();
  const bounds = await peek.boundingBox();
  await page.mouse.move(rect.x + 35, rect.y + 48, { steps: 16 });
  assert.deepEqual(await peek.boundingBox(), bounds);
  assert.equal(await page.evaluate(() => window.reveals), 1);
  await page.screenshot({ path: 'dist/checks/peek.png', animations: 'disabled' });
  // Crossing another card and leaving it in the same frame must not fetch it.
  await page.evaluate(() => {
    for (const i of [0, 2])
      document
        .querySelectorAll('.asset')
        [i].dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
  });
  await hidden();
  await card(2).hover();
  await page.waitForTimeout(230);
  assert.deepEqual(await reads(), [1]);
  assert.equal(await card(2).locator('.asset-peek').count(), 0);
  for (const i of [3, 5]) {
    await card(i).hover();
    await showing(i).waitFor();
    await page.waitForTimeout(230);
    assert.deepEqual(await reads(), [1]);
  }
  await card(4).hover();
  await showing(4).waitFor();
  await page.waitForFunction(() => window.originalReads.length === 2);
  assert(await thumb.isVisible());
  await card(0).hover();
  await showing(0).locator('.peek-original.ready').waitFor();
  assert.equal(await full.evaluate((img) => img.naturalWidth), 1200);
  await page.keyboard.up('z');
  await hidden();
  assert.deepEqual(await state(), before);
  assert.deepEqual(await reads(), [1, 4, 0]);
  await card(1).locator('.asset-peek').click();
  await showing(1).waitFor();
  await card(0).hover();
  await hidden();
  assert.deepEqual(await state(), before);
  await page.mouse.move(2, 2);
  await page.keyboard.down('z');
  await card(1).hover();
  await showing(1).waitFor();
  await page.keyboard.press('Escape');
  await hidden();
  await page.keyboard.up('z');
  assert.deepEqual(await state(), before);
  await page.keyboard.press('f');
  await card(0).locator('.asset-like.on').waitFor();
  await page.keyboard.press('Control+z');
  await card(0).locator('.asset-like.on').waitFor({ state: 'detached' });
  await hidden();
  const search = page.getByRole('searchbox');
  await search.focus();
  await card(1).hover();
  await page.keyboard.down('z');
  assert.equal(await search.inputValue(), 'z');
  await hidden();
  await page.keyboard.up('z');
  await search.clear();
  await search.blur();
  assert(
    await page.evaluate(() =>
      document.body.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'z',
          isComposing: true,
          cancelable: true,
          bubbles: true,
        }),
      ),
    ),
  );
  await hidden();
  for (const name of ['筛选', '快捷键']) {
    await button(name).click();
    await page.locator(name === '筛选' ? '.floating' : '.dialog').waitFor();
    const tile = await card(0).boundingBox();
    await page.mouse.move(tile.x + 30, tile.y + 40);
    await page.keyboard.down('z');
    await hidden();
    await page.keyboard.up('z');
    await page.keyboard.press('Escape');
  }
  await card(0).dblclick();
  await page.locator('.preview').waitFor();
  await page.keyboard.down('z');
  await hidden();
  await page.keyboard.up('z');
  await page.keyboard.press('Escape');
  await card(1).hover();
  await page.keyboard.down('z');
  await showing(1).waitFor();
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  await hidden();
  await page.keyboard.up('z');
  await page.keyboard.down('z');
  await showing(1).waitFor();
  await page.mouse.wheel(0, 260);
  await hidden();
  await page.keyboard.up('z');
  await page.waitForFunction(() => document.querySelector('.viewport').scrollTop > 0);
  const area = await viewport.boundingBox();
  await page.mouse.move(area.x + 3, area.y + 4);
  await page.mouse.down();
  await page.mouse.move(area.x + 135, area.y + 130);
  await page.locator('.marquee').waitFor();
  await page.keyboard.down('z');
  await hidden();
  await page.keyboard.up('z');
  await page.mouse.up();
  await button('切换到深色').click();
  await button('列表').click();
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 390, height: 790 });
  await page.locator('.sidebar').waitFor({ state: 'detached' });
  await viewport.evaluate((el) => {
    el.scrollTop = 0;
  });
  await card(0).hover();
  await page.keyboard.down('z');
  await showing(0).waitFor();
  assert(await contained());
  assert.equal(await peek.evaluate((el) => getComputedStyle(el).animationName), 'none');
  assert.equal(await peek.evaluate((el) => getComputedStyle(el).colorScheme), 'dark');
  await page.screenshot({ path: 'dist/checks/peek-narrow.png', animations: 'disabled' });
  await page.keyboard.up('z');
  await hidden();
  assert.deepEqual(issues, []);
  console.log(
    'Held Z, instant thumbnails, bounded original reads, shortcuts and compact peek passed.',
  );
} finally {
  await browser.close();
}
