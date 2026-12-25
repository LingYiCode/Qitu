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
  assert.deepEqual(errors, []);
  console.log('画廊和预览通过 · 可见交集、锚点、首行、取消与减弱动态效果');
} finally {
  await browser.close();
}
