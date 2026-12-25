// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { launchChromium } from './chromium.mjs';

const browser = await launchChromium();
try {
  for (const motion of [true, false]) {
    const page = await browser.newPage({
      offline: true,
      viewport: { width: 1440, height: 900 },
      reducedMotion: motion ? 'no-preference' : 'reduce',
    });
    const errors = [];
    page.setDefaultTimeout(6500);
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('request', (r) => {
      if (/^https?:/.test(r.url())) errors.push(r.url());
    });
    await page.addInitScript(() => {
      window.feedback = [];
      document.addEventListener('transitionrun', (e) => {
        if (e.target.matches('.view-mode') && e.pseudoElement === '::before')
          window.feedback.push('layout');
        if (e.target.matches('.palette button') && e.pseudoElement === '::after')
          window.feedback.push('palette');
        if (e.target.closest('.inspector .rating') && e.propertyName === 'scale')
          window.feedback.push('star');
      });
      document.addEventListener('animationstart', (e) => {
        if (e.target.closest('.asset-check') && e.animationName === 'qitu-check')
          window.feedback.push('check');
      });
    });
    const button = (name) => page.getByRole('button', { name, exact: true });
    const key = (k) => page.keyboard.press(k);
    const focused = (node) => node.evaluate((el) => el === document.activeElement);
    const settle = (node) =>
      node.evaluate(async (el) => {
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        await Promise.allSettled(el.getAnimations({ subtree: true }).map((a) => a.finished));
      });
    const fits = (input) =>
      input.evaluate((el) => {
        const style = getComputedStyle(el);
        const ctx = document.createElement('canvas').getContext('2d');
        ctx.font = style.fontSize + ' ' + style.fontFamily;
        return (
          ctx.measureText(el.placeholder).width <=
          el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)
        );
      });
    await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
    const demo = button('先逛逛示例库');
    const cards = page.locator('.welcome-art');
    await demo.hover();
    await settle(cards);
    assert.equal(
      await cards
        .locator('div')
        .nth(1)
        .evaluate((el) => getComputedStyle(el).translate !== 'none'),
      motion,
    );
    await demo.click();
    const tile = page.locator('.asset').first();
    await tile.locator('.asset-thumb :is(img,canvas[data-ready="true"])').waitFor();
    assert(
      await page
        .locator('.asset-thumb button, .asset-thumb .score')
        .evaluateAll(
          (nodes) =>
            nodes.length > 0 && nodes.every((n) => getComputedStyle(n).backdropFilter === 'none'),
        ),
    );
    await tile.locator('.asset-check').click();
    await page.locator('.asset.selected').waitFor();
    await settle(tile);
    const panel = page.locator('.inspector');
    assert(await fits(panel.getByLabel('添加标签')));
    const rating = panel.locator('.rating');
    await rating.evaluate((el) => {
      window.starWrites = 0;
      new MutationObserver(() => window.starWrites++).observe(el, {
        childList: true,
        attributes: true,
        subtree: true,
      });
    });
    await rating.getByLabel('2 星').hover();
    await settle(rating);
    const colors = await rating
      .locator('button')
      .evaluateAll((list) => list.map((el) => getComputedStyle(el).color));
    assert.equal(colors[0], colors[1]);
    assert.notEqual(colors[1], colors[2]);
    assert.equal(await page.evaluate(() => window.starWrites), 0);
    const palette = panel.locator('.palette button');
    for (const chip of [palette.first(), palette.last()]) {
      await chip.hover();
      await settle(chip);
      assert(
        await chip.evaluate((el) => {
          const tip = getComputedStyle(el, '::after');
          return tip.opacity === '1' && tip.content === JSON.stringify(el.dataset.color);
        }),
      );
    }
    // Keyboard users can enter the menu from the toolbar and return to its opener.
    const sort = button('排序与显示');
    await button('筛选').focus();
    await key('Tab');
    assert(await focused(sort));
    await key('Enter');
    const rows = page.locator('.floating > .menu-item');
    await rows.first().waitFor();
    assert(await focused(rows.first()));
    await key('ArrowUp');
    assert(await focused(rows.last()));
    await key('Home');
    await key('ArrowDown');
    assert(await focused(rows.nth(1)));
    await key('Escape');
    assert(await focused(sort));
    await button('快捷键').click();
    const keys = page.locator('.dialog:has(.key-list)');
    assert.equal(await keys.locator('section').count(), 4);
    assert(await keys.evaluate((el) => el.scrollHeight <= el.clientHeight));
    await key('Escape');
    await button('切换到深色').click();
    await page.setViewportSize({ width: 320, height: 650 });
    await page.getByPlaceholder('名称、标签、备注').waitFor();
    assert(await fits(page.getByRole('searchbox')));
    const modes = page.locator('.view-mode');
    await modes.evaluate(async (el) => {
      for (const i of [2, 1, 3]) {
        el.querySelectorAll('button')[i].click();
        await new Promise((done) => requestAnimationFrame(done));
      }
    });
    await settle(modes);
    const difference = await modes.evaluate((node) => {
      const slide = getComputedStyle(node, '::before');
      const x = parseFloat(slide.left) + new DOMMatrix(slide.transform).m41;
      const actual = node.querySelector('.active').getBoundingClientRect();
      return Math.max(
        Math.abs(node.getBoundingClientRect().left + x - actual.left),
        Math.abs(parseFloat(slide.width) - actual.width),
      );
    });
    assert(difference < 1, 'misaligned layout indicator');
    await key('?');
    await keys.waitFor();
    await keys.evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    assert(
      await keys.evaluate(
        (el) =>
          el.scrollWidth <= el.clientWidth &&
          el.querySelector('.dialog-heading').getBoundingClientRect().top >= 0,
      ),
    );
    await key('Escape');
    const events = await page.evaluate(() => window.feedback);
    if (motion) {
      for (const name of ['layout', 'palette', 'star', 'check'])
        assert(events.includes(name), 'missing ' + name + ' feedback');
    } else assert.deepEqual(events, []);
    assert.deepEqual(errors, []);
    await page.close();
  }
  console.log('Offline gallery controls, menu keys, slide alignment and reduced motion passed.');
} finally {
  await browser.close();
}
