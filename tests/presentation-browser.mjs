// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { launchChromium } from './chromium.mjs';

const browser = await launchChromium();
try {
  // Some headless Windows browsers deny fullscreen even with a real click.
  // Probe independently so an application regression cannot skip assertions.
  const probe = await browser.newPage({ offline: true });
  await probe.setContent('<button>Fullscreen</button>');
  await probe.evaluate(() => {
    document.querySelector('button').onclick = () => {
      window.activated = navigator.userActivation.isActive;
      window.request = (async () => {
        try {
          await document.documentElement.requestFullscreen({ navigationUI: 'hide' });
          return '';
        } catch (error) {
          return String(error);
        }
      })();
    };
  });
  await probe.bringToFront();
  await probe.locator('button').click();
  assert(await probe.evaluate(() => window.activated));
  const denied = await probe.evaluate(() => window.request);
  const supported = denied === '';
  if (supported) {
    assert(await probe.evaluate(() => document.fullscreenElement === document.documentElement));
    await probe.evaluate(() => document.exitFullscreen());
  } else {
    console.log('Skipping native fullscreen ownership checks. Independent click rejected:', denied);
  }
  await probe.close();
  const page = await browser.newPage({
    offline: true,
    viewport: { width: 1280, height: 800 },
    reducedMotion: 'no-preference',
  });
  const issues = [];
  page.setDefaultTimeout(8000);
  page.on('pageerror', (e) => issues.push(e.message));
  page.on('request', (r) => {
    if (/^https?:/.test(r.url())) issues.push(r.url());
  });
  await page.addInitScript(() => {
    window.plays = 0;
    document.addEventListener('play', () => window.plays++, true);
  });
  const button = (name, scope = page) => scope.getByRole('button', { name, exact: true });
  const key = (k) => page.keyboard.press(k);
  const preview = page.locator('dialog.preview[open]');
  const full = page.locator('dialog.preview.presenting');
  const regular = page.locator('dialog.preview[open]:not(.presenting)');
  const stage = preview.locator('.preview-stage');
  const count = (n) =>
    preview
      .locator('.preview-count')
      .filter({ hasText: n + ' / 16' })
      .waitFor();
  const canvas = preview.locator('.preview-canvas');
  const native = (enabled) =>
    page.waitForFunction(
      (enabled) => document.fullscreenElement === (enabled ? document.documentElement : null),
      enabled,
    );
  const visibility = (opacity) =>
    page.waitForFunction(
      (v) => getComputedStyle(document.querySelector('.preview-head')).opacity === v,
      opacity,
    );
  const geometry = () =>
    stage.evaluate(async (el) => {
      await Promise.allSettled(el.getAnimations().map((a) => a.finished));
      const box = el.getBoundingClientRect();
      const r = el.querySelector('.preview-canvas').getBoundingClientRect();
      return [
        r.width,
        r.height,
        r.left - box.left + (r.width - box.width) / 2,
        r.top - box.top + (r.height - box.height) / 2,
      ].map(Math.round);
    });
  const shot = (name) =>
    page.screenshot({ path: 'dist/checks/' + name + '.png', animations: 'disabled' });
  await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
  await page.bringToFront();
  await button('先逛逛示例库').click();
  const first = page.locator('.asset').first();
  await first.waitFor();
  assert(
    await page.evaluate(() =>
      document.body.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'F5', bubbles: true, cancelable: true }),
      ),
    ),
  );
  await first.dblclick();
  await regular.waitFor();
  await button('预览详情 (I)').click();
  const inspector = preview.locator('.inspector');
  const tag = inspector.getByLabel('添加标签');
  await tag.focus();
  await key('F5');
  await regular.waitFor();
  await button('加入文件夹', inspector).click();
  await preview.locator('.floating').waitFor();
  await key('F5');
  await regular.waitFor();
  await key('Escape');
  await preview.locator('.floating').waitFor({ state: 'detached' });
  await button('放大').click();
  const box = await stage.boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 33, box.y + box.height / 2 - 21);
  await page.mouse.up();
  const before = await geometry();
  assert.deepEqual(before.slice(-2), [33, -21]);
  await button('全屏浏览 (F5)').click();
  await full.waitFor();
  await native(supported);
  assert.deepEqual(await geometry(), before);
  assert(
    await stage.evaluate(
      (node) => node.clientWidth === innerWidth && node.clientHeight === innerHeight,
    ),
  );
  assert(!(await inspector.isVisible()));
  assert(!(await preview.locator('.preview-base').isVisible()));
  assert(!(await preview.locator('.preview-head strong').isVisible()));
  await visibility('0');
  await page.mouse.move(330, 315);
  await visibility('1');
  await key('Tab');
  assert(
    await page.evaluate(
      () =>
        document.activeElement.matches('.preview button:focus-visible') &&
        getComputedStyle(document.activeElement).outlineStyle !== 'none',
    ),
  );
  await page.locator('.presenting[data-idle]').waitFor();
  await visibility('1');
  await button('退出全屏浏览 (Esc)').focus();
  await key('Enter');
  await regular.waitFor();
  await native(false);
  assert.deepEqual(await geometry(), before);
  assert(await inspector.isVisible());
  await button('预览详情 (I)').click();
  await key('0');
  await key('c');
  await preview.locator('.mark-overlay.drawing').waitFor();
  const picture = await canvas.boundingBox();
  await page.mouse.move(picture.x + picture.width * 0.3, picture.y + picture.height * 0.3);
  await page.mouse.down();
  await page.mouse.move(picture.x + picture.width * 0.6, picture.y + picture.height * 0.7);
  await page.mouse.up();
  const note = page.getByLabel('标注内容');
  await note.fill('隐藏标注文字');
  await key('F5');
  assert.equal(await note.inputValue(), '隐藏标注文字');
  await button('保存标注').click();
  await preview.locator('.mark-rect').click();
  await preview.locator('.mark-banner').waitFor();
  await key('F5');
  await native(supported);
  await full.waitFor();
  assert.equal(await full.evaluate((el) => getComputedStyle(el).outlineStyle), 'none');
  await preview.locator('.mark-banner').waitFor({ state: 'hidden' });
  assert(!(await preview.locator('.mark-overlay').count()));
  await stage.click();
  await key('Delete');
  await key('c');
  await count(1);
  await key('Escape');
  await regular.waitFor();
  await native(false);
  await preview.locator('.mark-banner').filter({ hasText: '隐藏标注文字' }).waitFor();
  await key('Escape');
  await key('F5');
  await full.waitFor();
  await native(supported);
  await key('ArrowRight');
  await count(2);
  await key('ArrowLeft');
  await count(1);
  await shot('presentation');
  await key('F5');
  await native(false);
  await regular.waitFor();
  if (supported) {
    await key('F5');
    await native(true);
    await page.evaluate(() => document.exitFullscreen());
    await regular.waitFor();

    // A late native grant after a second F5 must return to the window.
    await page.evaluate(() => {
      const root = document.documentElement;
      root.requestFullscreen = async function () {
        await Element.prototype.requestFullscreen.call(this);
        await new Promise((done) => (window.finishRequest = done));
      };
    });
    await key('F5');
    await page.waitForFunction(() => typeof window.finishRequest === 'function');
    await key('F5');
    await regular.waitFor();
    await page.evaluate(() => window.finishRequest());
    await native(false);
  }
  await page.evaluate(() => {
    document.documentElement.requestFullscreen = () =>
      Promise.reject(new DOMException('Denied', 'NotAllowedError'));
  });
  await page.setViewportSize({ width: 320, height: 680 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.keyboard.down('F5');
  await page.keyboard.down('F5');
  await page.keyboard.up('F5');
  await full.waitFor();
  await native(false);
  assert(await preview.evaluate((el) => el.scrollWidth <= el.clientWidth));
  assert.equal(
    await preview
      .locator('.preview-head')
      .evaluate((el) => getComputedStyle(el).transitionDuration),
    '0s',
  );
  await button('下一项', preview).click();
  await button('上一项', preview).click();
  await shot('presentation-narrow');
  await button('退出全屏浏览 (Esc)').click();
  await regular.waitFor();
  assert(await preview.evaluate((el) => el.scrollWidth <= el.clientWidth));

  // The host was already fullscreen. No request or exit belongs to the preview.
  await page.evaluate(() => {
    delete document.documentElement.requestFullscreen;
  });
  if (supported) await page.evaluate(() => document.body.requestFullscreen());
  await key('F5');
  await full.waitFor();
  await key('Escape');
  await regular.waitFor();
  await button('关闭预览').click();
  await preview.waitFor({ state: 'detached' });
  if (supported) {
    assert(await page.evaluate(() => document.fullscreenElement === document.body));
    await page.evaluate(() => document.exitFullscreen());
  }

  // Toggling mode must not remount or start a video.
  await page.reload();
  await page.locator('.welcome').waitFor();
  await page.getByLabel('选择文件', { exact: true }).evaluate(async (input) => {
    const canvas = document.createElement('canvas');
    canvas.width = 140;
    canvas.height = 88;
    const g = canvas.getContext('2d');
    const stream = canvas.captureStream(20);
    const recorder = new MediaRecorder(stream, { mimeType: 'video/webm;codecs=vp8' });
    const ready = new Promise((resolve) => (recorder.ondataavailable = (e) => resolve(e.data)));
    recorder.start();
    for (let i = 0; i < 12; i++) {
      g.fillStyle = 'hsl(' + i * 20 + ' 45% 63%)';
      g.fillRect(0, 0, 140, 88);
      await new Promise((r) => setTimeout(r, 60));
    }
    recorder.stop();
    const data = await ready;
    stream.getTracks().forEach((t) => t.stop());
    const transfer = new DataTransfer();
    transfer.items.add(new File([data], '播放状态.webm', { type: 'video/webm' }));
    input.files = transfer.files;
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await first.dblclick();
  await page.waitForFunction(() => document.querySelector('.preview video')?.readyState >= 2);
  await page.evaluate(() => {
    window.player = document.querySelector('.preview video');
    window.player.currentTime = 0.2;
  });
  await key('F5');
  await full.waitFor();
  await key('Escape');
  await regular.waitFor();
  await native(false);
  assert(
    await page.evaluate(
      () =>
        window.player === document.querySelector('.preview video') &&
        window.player.paused &&
        Math.abs(window.player.currentTime - 0.2) < 0.05 &&
        window.plays === 0,
    ),
  );
  assert.deepEqual(issues, []);
  console.log(
    'Offline presentation, zoom, focus, fallback and video pause passed.' +
      (supported
        ? ' Native fullscreen ownership and late grants passed.'
        : ' Window mode verified.'),
  );
} finally {
  await browser.close();
}
