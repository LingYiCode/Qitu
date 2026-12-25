// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { emptyFilters } from '../src/core/model.ts';
import { launchChromium } from './chromium.mjs';

// All fixtures belong to the throwaway offline browser profile.
async function seed(page) {
  await page.evaluate(async (filters) => {
    const db = await new Promise((resolve, reject) => {
      const req = indexedDB.open('qitu-browser-library');
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
    const label = (n) => String(n).padStart(4, '0');
    const folders = Array.from({ length: 2000 }, (_, i) => ({
      name: '目录' + label(i),
      id: 'f' + i,
      parent: i % 5 === 0 ? '' : 'f' + (i > 1995 ? i - 1 : i - (i % 5)),
    }));
    const smart = Array.from({ length: 300 }, (_, i) => ({
      name: '归档' + label(i),
      id: 's' + i,
      filters,
    }));
    const c = document.createElement('canvas');
    c.width = 80;
    c.height = 60;
    c.getContext('2d').fillRect(0, 0, 80, 60);
    const blob = await new Promise((resolve) => c.toBlob(resolve));
    const tx = db.transaction(['metadata', 'assets', 'thumbnails', 'originals'], 'readwrite');
    const done = new Promise((resolve, reject) => {
      tx.oncomplete = resolve;
      tx.onabort = () => reject(tx.error);
    });
    const meta = tx.objectStore('metadata');
    meta.put({ revision: 1, count: 100, id: 'qa' }, 'header');
    meta.put(folders, 'folders');
    meta.put(smart, 'smart');
    for (let i = 0; i < 100; i++) {
      const id = i.toString(16).padStart(64, '0');
      tx.objectStore('assets').put({
        id,
        name: '素材' + i,
        ext: 'png',
        width: 80,
        height: 60,
        size: blob.size,
        created: i,
        modified: i,
        favorite: false,
        rating: 0,
        removed: 0,
        note: '',
        source: '',
        duration: 0,
        fingerprint: id.slice(-16),
        colors: ['#000000'],
        folders: ['f' + (i || 1999)],
        tags: Array.from({ length: 20 }, (_, j) => '标签' + label(i * 20 + j)),
      });
      tx.objectStore('thumbnails').put(blob, id);
      tx.objectStore('originals').put(blob, id);
    }
    await done;
    db.close();
  }, emptyFilters);
  await page.reload();
  await page.locator('.item-count').getByText('100', { exact: true }).waitFor();
}

const browser = await launchChromium();
try {
  const page = await browser.newPage({ offline: true, viewport: { width: 320, height: 820 } });
  page.setDefaultTimeout(6500);
  const errors = [];
  page.on('request', (r) => {
    if (/^https?:/.test(r.url())) errors.push(r.url());
  });
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => {
    Object.defineProperty(navigator.storage, 'getDirectory', { value: undefined });
  });
  await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
  await page.locator('.welcome').waitFor();
  for (const [width, height] of [
    [320, 820],
    [320, 568],
    [320, 410],
    [568, 320],
    [390, 790],
  ]) {
    await page.setViewportSize({ width, height });
    assert(
      await page.locator('.viewport').evaluate((view) => {
        const buttons = view.querySelector('.button-pair').getBoundingClientRect();
        const art = view.querySelector('.welcome-art').getBoundingClientRect();
        return (
          view.scrollWidth <= view.clientWidth &&
          buttons.left >= 0 &&
          buttons.right <= innerWidth &&
          art.left >= 0 &&
          art.right <= innerWidth &&
          buttons.top >= art.bottom
        );
      }),
      'welcome overflow at ' + width + 'x' + height,
    );
  }
  await page.setViewportSize({ width: 1440, height: 900 });
  await seed(page);
  const nav = page.locator('.sidebar nav');
  const row = (n) => nav.locator('[data-import-folder="f' + n + '"]');
  const button = (name, scope = page) => scope.getByRole('button', { name, exact: true });
  const input = (name) => page.getByLabel(name, { exact: true });
  const focus = async (n) =>
    page.waitForFunction(
      (n) => document.activeElement.closest('.nav-row')?.dataset.importFolder === 'f' + n,
      n,
    );
  async function jump(label) {
    await page.keyboard.press('Control+j');
    await input('查找分类').fill(label);
    await page.locator('.jump-list [aria-selected="true"]').filter({ hasText: label }).waitFor();
    await page.keyboard.press('Enter');
    await page.locator('.jump').waitFor({ state: 'detached' });
  }
  async function verifySelected(label) {
    const selected = nav.locator('[aria-current="page"]').filter({ hasText: label });
    await selected.waitFor();
    assert(
      await selected.evaluate((el) => {
        const nav = el.closest('nav');
        const rect = el.getBoundingClientRect();
        const box = nav.getBoundingClientRect();
        return (
          rect.top >= box.top - 1 &&
          rect.bottom <= box.bottom + 1 &&
          nav.scrollWidth <= nav.clientWidth
        );
      }),
      label + ' outside navigation viewport',
    );
    assert((await nav.locator('.nav-row').count()) < 100);
  }
  await row(0).locator('.nav-link').focus();
  await page.keyboard.press('ArrowLeft');
  await row(1).waitFor({ state: 'detached' });
  await page.keyboard.press('ArrowRight');
  await row(1).waitFor();
  await page.keyboard.press('ArrowRight');
  await focus(1);
  await page.keyboard.press('ArrowLeft');
  await focus(0);
  await page.keyboard.press('End');
  await focus(1999);
  await page.keyboard.press('ArrowLeft');
  await focus(1998);
  await page.keyboard.press('Enter');
  await verifySelected('目录1998');
  await row(1995).locator('.folder-toggle').click();
  await row(1999).waitFor({ state: 'detached' });
  await jump('目录1999');
  await verifySelected('目录1999');
  await button('文件夹', nav).click();
  await row(1999).waitFor({ state: 'detached' });
  await jump('目录1204');
  await verifySelected('目录1204');
  await page.keyboard.press('Alt+ArrowLeft');
  await verifySelected('目录1999');
  await nav.evaluate((el) => {
    el.scrollTop = 0;
  });
  await row(0).locator('.folder-toggle').click();
  await row(1).waitFor({ state: 'detached' });
  assert.equal(await nav.evaluate((el) => el.scrollTop), 0);
  await row(0).locator('.folder-toggle').click();
  await jump('归档0299');
  await verifySelected('归档0299');

  await button('展开标签', nav).click();
  assert.equal(await nav.locator('[data-import-tag]').count(), 32);
  await button('下一页', nav).click();
  await input('查找侧栏标签').fill('标签1999');
  assert.equal(await nav.locator('[data-import-tag]').count(), 1);
  await button('管理标签', nav).click();
  assert.equal(await page.locator('.tag-management > div').count(), 24);
  await input('查找要管理的标签').fill('标签1999');
  await button('重命名 标签1999').click();
  await page.getByRole('textbox', { name: '重命名标签' }).fill('末页标签');
  await button('确定').click();
  await page.locator('.dialog').waitFor({ state: 'detached' });
  await input('查找侧栏标签').fill('末页标签');
  await nav.locator('[data-import-tag="末页标签"]').waitFor();
  await input('查找侧栏标签').blur();
  await page.keyboard.press('Control+z');
  await nav.locator('[data-import-tag="末页标签"]').waitFor({ state: 'detached' });

  await jump('目录1998');
  await row(1998).hover();
  await button('管理 目录1998').click();
  await button('编辑或移动').click();
  const parent = page.locator('.dialog select');
  assert.equal(await parent.inputValue(), 'f1997');
  assert((await parent.locator('option').count()) <= 66);
  await input('查找上级文件夹').fill('目录1999');
  assert.equal(await parent.locator('option[value="f1999"]').count(), 0);
  await input('查找上级文件夹').fill('目录1204');
  await parent.selectOption('f1204');
  await input('查找上级文件夹').clear();
  assert.equal(await parent.inputValue(), 'f1204');
  await button('确定').click();
  await page.locator('.dialog').waitFor({ state: 'detached' });
  await verifySelected('目录1998');
  await page.keyboard.press('Control+z');
  await page.locator('.toast').filter({ hasText: '已撤销' }).waitFor();
  await verifySelected('目录1998');
  await page.locator('.asset').first().click();
  await button('加入文件夹', page.locator('.inspector')).click();
  assert.equal(await page.locator('.folder-choices .menu-item').count(), 32);
  await input('查找文件夹').fill('目录1204');
  await page.locator('.folder-choices .menu-item').filter({ hasText: '目录1204' }).click();
  await page.locator('.toast').filter({ hasText: '已加入「目录1204」' }).waitFor();
  await nav.evaluate((el) => {
    const list = el.querySelector('.nav-rows');
    el.scrollTop = list.offsetTop + (list.offsetHeight * 1300) / 2000;
  });
  await row(1304).waitFor();
  await page.locator('.asset').first().dragTo(row(1304));
  await page.locator('.toast').filter({ hasText: '已加入「目录1304」' }).waitFor();
  await row(1304).locator('.nav-link').click();
  await verifySelected('目录1304');
  assert.equal(await row(1304).locator('small').textContent(), '1');
  await page.setViewportSize({ width: 320, height: 760 });
  await button('打开侧栏').click();
  await verifySelected('目录1304');
  await row(1304).locator('.nav-link').click();
  await nav.waitFor({ state: 'detached' });

  const bar = page.locator('.selection-bar');
  async function checkActions(expected, sixDigits = false) {
    assert.equal(await bar.locator('button').count(), expected);
    for (const width of [460, 361, 360, 320]) {
      await page.setViewportSize({ width, height: 650 });
      assert(
        await bar.evaluate((node, sixDigits) => {
          // Exercise the six-digit counter width without seeding 100k assets in CI.
          const counter = node.querySelector('b').lastChild;
          const original = counter.nodeValue;
          const digits = (100000).toLocaleString();
          if (sixDigits) counter.nodeValue = digits;
          const box = node.getBoundingClientRect();
          const visible = [...node.querySelectorAll('button')].every((button) => {
            const r = button.getBoundingClientRect();
            return (
              r.width >= 28 &&
              r.left >= box.left &&
              r.right <= box.right &&
              button.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2))
            );
          });
          if (sixDigits) counter.nodeValue = original;
          return visible && box.left >= 0 && box.right <= innerWidth;
        }, sixDigits),
        'selection controls clipped at ' + width + 'px',
      );
      assert(
        await page.locator('footer').evaluate((footer, sixDigits) => {
          const summary = footer.querySelector('.summary-count');
          const numbers = summary.querySelector('[aria-hidden="true"]').lastChild;
          const original = numbers.nodeValue;
          const label = '已选 ' + original + ' 项素材';
          if (summary.title !== label || summary.querySelector('.sr-only').textContent !== label)
            return false;
          const digits = (100000).toLocaleString();
          if (sixDigits) numbers.nodeValue = digits + ' / ' + digits;
          const fits =
            summary.clientHeight <= 20 &&
            footer.scrollWidth <= footer.clientWidth &&
            footer.querySelector('input[type="range"]').clientWidth >= 32 &&
            [...footer.querySelectorAll('button')].every((el) => el.clientWidth >= 24);
          if (sixDigits) numbers.nodeValue = original;
          return fits;
        }, sixDigits),
        'compact footer clipped at ' + width + 'px',
      );
    }
  }
  await jump('全部素材');
  await page.locator('.item-count').getByText('100', { exact: true }).waitFor();
  await page.locator('.asset').first().click();
  await page.keyboard.press('Control+a');
  await bar.getByText('已选 100', { exact: true }).waitFor();
  await checkActions(6, true);
  await button('取消选择', bar).click();
  await page.locator('.asset').first().click();
  await page.keyboard.press('Shift+ArrowRight');
  await button('双图对比 (C)', bar).waitFor();
  await checkActions(7);
  await button('批量移入回收站', bar).focus();
  await page.keyboard.press('Tab');
  assert(await button('取消选择', bar).evaluate((el) => el.matches(':focus-visible')));
  await button('批量移入回收站', bar).click();
  await bar.waitFor({ state: 'detached' });
  await jump('回收站');
  await page.locator('.item-count').getByText('2', { exact: true }).waitFor();
  await page.locator('.asset').first().click();
  await page.keyboard.press('Control+a');
  await button('批量恢复', bar).waitFor();
  await checkActions(4);
  await button('批量恢复', bar).click();
  await bar.waitFor({ state: 'detached' });
  assert.deepEqual(errors, []);
  console.log('Offline folder windowing, jumps, drag, paged choices and compact screens passed.');
} finally {
  await browser.close();
}
