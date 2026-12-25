// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { launchChromium } from './chromium.mjs';

const browser = await launchChromium();
try {
  for (const reducedMotion of ['no-preference', 'reduce']) {
    const page = await browser.newPage({
      offline: true,
      reducedMotion,
      viewport: { width: 1400, height: 900 },
    });
    page.setDefaultTimeout(8000);
    const motion = reducedMotion === 'no-preference';
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('request', (r) => {
      if (/^https?:/.test(r.url())) errors.push(r.url());
    });
    // Observe actual CSS effects, including their final geometry, without
    // forcing an artificial duration or waiting arbitrary amounts of time.
    await page.addInitScript(() => {
      window.controls = [];
      document.addEventListener('animationstart', (e) => {
        if (e.animationName.startsWith('qitu-')) window.controls.push(e.animationName);
      });
      document.addEventListener('transitionrun', (e) => {
        if (e.target.matches('.workspace') && e.pseudoElement === '::after') {
          if (e.propertyName === 'opacity') window.controls.push('shade');
        } else if (e.target.matches('.search, .btn > svg')) {
          window.controls.push(e.propertyName);
        }
      });
    });
    const button = (name) => page.getByRole('button', { name, exact: true });
    const settle = (locator) =>
      locator.evaluate(async (node) => {
        await Promise.allSettled(node.getAnimations({ subtree: true }).map((a) => a.finished));
      });
    await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
    await button('先逛逛示例库').click();
    await page.locator('.asset').first().waitFor();
    await button('收起侧栏').click();
    await button('打开侧栏').click();
    await page.locator('.sidebar').waitFor();
    await page.keyboard.press('i');
    await page.locator('.inspector').waitFor({ state: 'detached' });
    await page.keyboard.press('i');
    await page.locator('.inspector').waitFor();

    const sort = button('排序与显示');
    const icon = sort.locator('svg').first();
    const scale = () => icon.evaluate((el) => Number.parseFloat(getComputedStyle(el).scale) || 1);
    await sort.hover();
    const box = await sort.boundingBox();
    await page.mouse.down();
    await settle(sort);
    assert.equal((await scale()) < 1, motion);
    assert.deepEqual(await sort.boundingBox(), box);
    await page.mouse.up();
    const menu = page.locator('.floating');
    await menu.waitFor();
    await settle(menu);
    await settle(sort);
    assert.equal(await scale(), 1);
    const panel = await menu.boundingBox();
    assert(Math.abs(panel.x + panel.width - (box.x + box.width)) < 1);
    await page.keyboard.press('Escape');
    // Closing the menu releases shortcuts immediately, even during the transition.
    await page.keyboard.press('Control+j');
    const dialog = page.locator('.dialog[open]');
    await dialog.waitFor();
    assert(await page.getByLabel('查找分类').evaluate((el) => el === document.activeElement));
    await settle(dialog);
    await page.keyboard.press('Escape');
    await page.keyboard.press('Control+k');
    assert(await page.getByRole('searchbox').evaluate((el) => el === document.activeElement));
    await page.keyboard.press('Tab');
    assert(await page.evaluate(() => document.activeElement.matches('button:focus-visible')));
    await page.locator('.asset').first().click();
    await page.keyboard.press('4');
    const toast = page.locator('.toast');
    await toast.waitFor();
    await settle(toast);
    const notice = await toast.boundingBox();
    assert(Math.abs(notice.x + notice.width / 2 - 700) < 1);
    await page.keyboard.press('Control+z');
    await toast.filter({ hasText: '已撤销' }).waitFor();
    await button('相似图查重').click();
    await button('宽松').click();
    await button('开始扫描').click();
    const pick = button('勾选当前候选图');
    await pick.click();
    await settle(pick);
    assert.equal(await pick.getAttribute('aria-pressed'), 'true');
    assert.equal(
      await pick.locator('path').evaluate((p) => getComputedStyle(p).strokeDashoffset),
      '0px',
    );
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'detached' });
    const events = await page.evaluate(() => window.controls);
    if (motion) {
      for (const name of [
        'scale',
        'rotate',
        'qitu-menu',
        'qitu-dialog',
        'qitu-panel',
        'qitu-notice',
        'qitu-check',
        'qitu-focus',
      ]) {
        assert(events.includes(name), name + ' missing from ' + events);
      }
      assert(events.filter((n) => n === 'shade').length >= 2);
    } else assert.deepEqual(events, []);
    assert.deepEqual(errors, []);
    await page.close();
  }
  console.log('Control motion, keyboard handoff, menu alignment and reduced motion passed.');
} finally {
  await browser.close();
}
