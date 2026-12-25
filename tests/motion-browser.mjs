// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { launchChromium } from './chromium.mjs';

const browser = await launchChromium();
try {
  const page = await browser.newPage({
    offline: true,
    reducedMotion: 'no-preference',
    viewport: { width: 1440, height: 900 },
  });
  page.setDefaultTimeout(8000);
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  // Hold the first frame so even slow CI machines see the same geometry and interruptions.
  await page.addInitScript(() => {
    window.motion = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...args) {
      const animation = animate.apply(this, args);
      if (['gallery-flip', 'preview-open', 'preview-switch'].includes(animation.id)) {
        animation.pause();
        animation.currentTime = 0;
        window.motion.push(animation);
      }
      return animation;
    };
  });
  const button = (name) => page.getByRole('button', { name, exact: true });
  const viewport = page.locator('.viewport');
  const first = page.locator('.asset').first();
  const active = () =>
    page.evaluate(() =>
      window.motion
        .filter((a) => a.playState === 'paused')
        .map((a) => a.effect.target.dataset.id || a.id),
    );
  const finish = () =>
    page.evaluate(() =>
      window.motion.splice(0).forEach((a) => {
        if (a.playState === 'paused') a.finish();
      }),
    );
  const visible = () =>
    viewport.evaluate((box) => {
      const { top, bottom } = box.getBoundingClientRect();
      const rects = {};
      for (const card of box.querySelectorAll('.asset')) {
        const r = card.getBoundingClientRect();
        if (r.bottom > top && r.top < bottom)
          rects[card.dataset.id] = [r.x, r.y, r.width, r.height];
      }
      return rects;
    });
  async function checkFlip(name) {
    const before = await visible();
    await button(name).click();
    const ids = await active();
    const start = await visible();
    await finish();
    const after = await visible();
    assert(ids.length > 0);
    assert.deepEqual(
      ids.sort(),
      Object.keys(after)
        .filter((id) => id in before)
        .sort(),
    );
    for (const id of ids)
      assert(
        start[id].every((n, i) => Math.abs(n - before[id][i]) < 1),
        'starting box: ' + id,
      );
  }
  async function zoom() {
    const size = Number(await page.getByLabel('缩略图大小').inputValue());
    await page.keyboard.down('Alt');
    await page.mouse.wheel(0, -120);
    await page.keyboard.up('Alt');
    await page.waitForFunction(
      (prev) => Number(document.querySelector('[aria-label="缩略图大小"]').value) > prev,
      size,
    );
    assert.deepEqual(await active(), []);
  }
  await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
  await button('先逛逛示例库').click();
  await first.click();
  await page.locator('.inspector .name-input').waitFor();
  assert.deepEqual(await active(), []);
  await checkFlip('自适应');
  await viewport.evaluate((box) => (box.scrollTop = box.querySelector('.gallery').offsetTop));
  await first.hover();
  await zoom();
  await checkFlip('瀑布流');
  assert.equal(await viewport.evaluate((box) => box.scrollTop), 0);
  assert((await first.boundingBox()).y >= (await viewport.boundingBox()).y + 4);
  await page.screenshot({ path: 'dist/checks/motion-top.png' });

  await viewport.evaluate((box) => (box.scrollTop = 130));
  const target = page.locator('.asset[aria-posinset="6"]');
  const old = await target.boundingBox();
  const y = Math.round(old.y + old.height / 2);
  await page.mouse.move(old.x + old.width / 2, y);
  await zoom();
  const next = await target.boundingBox();
  assert(Math.abs(next.y + ((y - old.y) / old.height) * next.height - y) < 1);
  await checkFlip('网格');
  await button('列表').click();
  assert((await active()).length > 0);
  await viewport.evaluate((box) => (box.scrollTop = 0));
  await page.waitForFunction(() => !window.motion.some((a) => a.playState === 'paused'));
  await button('网格').click();
  assert((await active()).length > 0);
  await viewport.hover();
  await page.mouse.wheel(0, -120);
  await page.waitForFunction(() => !window.motion.some((a) => a.playState === 'paused'));

  await first.click();
  await page.keyboard.press('Space');
  assert.deepEqual(await active(), ['preview-open']);
  await page.keyboard.press('ArrowRight');
  assert.deepEqual(await active(), ['preview-switch']);
  await page.keyboard.press('ArrowLeft');
  assert.deepEqual(await active(), ['preview-switch']);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.waitForFunction(() => !window.motion.some((a) => a.playState === 'paused'));
  await finish();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Escape');
  await button('自适应').click();
  await first.dblclick();
  await page.locator('dialog.preview[open]').waitFor();
  assert.equal(await page.evaluate(() => window.motion.length), 0);

  // Keep the covered virtual window idle. In particular, the non-scrolling
  // preview stage must not force layout by reading scrollTop on every key.
  const preview = page.locator('dialog.preview[open]');
  const key = (name) => page.keyboard.press(name);
  const counter = (label) => preview.locator('.preview-count').filter({ hasText: label }).waitFor();
  const start = await viewport.evaluate((box) => {
    window.scrollReads = 0;
    const stage = document.querySelector('.preview-stage');
    const scroll = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollTop');
    Object.defineProperty(stage, 'scrollTop', {
      get() {
        window.scrollReads++;
        return scroll.get.call(this);
      },
    });
    return [box.scrollTop, box.querySelector('.asset.selected').dataset.id];
  });
  for (let i = 0; i < 15; i++) await key('ArrowRight');
  await counter('16 / 16');
  assert.deepEqual(
    await viewport.evaluate((box) => [
      box.scrollTop,
      box.querySelector('.asset.selected').dataset.id,
      window.scrollReads,
    ]),
    [...start, 0],
  );
  const tag = preview.getByLabel('添加标签');
  const chip = preview.locator('.chip').filter({ hasText: '最后一项' });
  await key('t');
  await page.waitForFunction(() => document.activeElement.matches('.preview .tag-box input'));
  await tag.fill('最后一项');
  await key('Enter');
  await chip.waitFor();
  await tag.blur();
  await key('ArrowLeft');
  await counter('15 / 16');
  await chip.waitFor({ state: 'detached' });
  await key('ArrowRight');
  await chip.waitFor();
  await key('Control+z');
  await chip.waitFor({ state: 'detached' });
  await key('i');
  await key('Delete');
  await counter('15 / 15');
  await key('Control+z');
  await counter('15 / 16');
  await key('ArrowRight');
  await counter('16 / 16');
  const name = await preview.locator('.preview-head strong').textContent();
  await key('F5');
  await page.locator('.preview.presenting').waitFor();
  // Chrome forbids resizing the native fullscreen window. Resize the
  // emulated content viewport while the session remains active.
  const cdp = await page.context().newCDPSession(page);
  const resize = (width, height) =>
    cdp.send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      mobile: false,
      deviceScaleFactor: 1,
    });
  await resize(320, 650);
  await page.waitForFunction(() => innerWidth === 320);
  await key('Escape');
  await page.locator('.preview:not(.presenting)').waitFor();
  await key('Escape');
  await preview.waitFor({ state: 'detached' });
  async function selectedVisible(position) {
    await page.waitForFunction((position) => {
      const current = document.querySelector('.asset.selected');
      if (current?.getAttribute('aria-posinset') !== String(position)) return false;
      const r = current.getBoundingClientRect();
      const outer = document.querySelector('.viewport').getBoundingClientRect();
      return r.top >= outer.top - 1 && r.bottom <= outer.bottom + 1;
    }, position);
  }
  await selectedVisible(16);
  assert(name.startsWith(await page.locator('.asset.selected').getAttribute('aria-label')));
  await key('Space');
  await preview.waitFor();
  await resize(1440, 900);
  for (let i = 0; i < 15; i++) await key('ArrowLeft');
  await key('Escape');
  await selectedVisible(1);
  await page.locator('.asset[aria-posinset="6"]').dblclick();
  await preview.waitFor();
  await resize(320, 650);
  await key('Escape');
  await selectedVisible(6);
  // With one column, each mounted row is directly observable by its position.
  // A jump skips look-ahead. A scroll adds at most 240px ahead, then releases it.
  await button('网格').click();
  await page.locator('.viewport.grid').waitFor();
  const [row, height] = await viewport.evaluate((box) => {
    const [a, b] = box.querySelectorAll('.asset');
    return [b.getBoundingClientRect().top - a.getBoundingClientRect().top, box.clientHeight];
  });
  assert(row > 240);
  const windowAt = async (top, lead = 0) => {
    await viewport.evaluate((box, top) => (box.scrollTop = top), top);
    const first = Math.floor((top - 320 + Math.min(lead, 0)) / row) + 1;
    const last = Math.ceil((top + height + 320 + Math.max(lead, 0)) / row);
    await page.waitForFunction(
      ([first, last]) => {
        const cards = document.querySelectorAll('.asset');
        return (
          Number(cards[0].ariaPosInSet) === first &&
          Number(cards[cards.length - 1].ariaPosInSet) === last
        );
      },
      [first, last],
    );
  };
  const down = row * 12 - height - 320 - 40;
  const up = row * 5 + 320 + 40;
  await windowAt(down - 128);
  await windowAt(down, 240);
  await windowAt(down);
  await windowAt(up + 128);
  await windowAt(up, -240);
  await windowAt(up);
  assert.deepEqual(errors, []);
  console.log('画廊和预览通过 · 可见交集、锚点、首行、取消与减弱动态效果');
} finally {
  await browser.close();
}
