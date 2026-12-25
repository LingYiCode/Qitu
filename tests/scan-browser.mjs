// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

export async function scanBrowser(browser, shots) {
  const context = await browser.newContext({
    offline: true,
    viewport: { width: 1260, height: 860 },
  });
  try {
    const page = await context.newPage();
    const errors = [];
    page.setDefaultTimeout(8000);
    page.on('pageerror', (err) => errors.push(err.message));
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push(msg.text());
    });
    page.on('request', (req) => {
      if (/^https?:/i.test(req.url())) errors.push(req.url());
    });
    const button = (name) => page.getByRole('button', { name, exact: true });
    const checkCount = (n) =>
      page.waitForFunction(
        (n) => document.querySelector('.item-count')?.textContent === String(n),
        n,
      );
    const shot = (name) =>
      page.screenshot({ path: shots + '/' + name + '.png', animations: 'disabled' });
    await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
    await page.locator('.welcome').waitFor();
    // Each PNG has different bytes, while the scene geometry and palette stay nearly identical.
    await page.getByLabel('选择文件', { exact: true }).evaluate(async (input) => {
      const files = new DataTransfer();
      for (const [label, count, sky, accent, base] of [
        ['山色', 3, '#d1e6e4', '#f6ba58', '#27666a'],
        ['夜色', 2, '#413970', '#f5d492', '#c66d71'],
        ['独立', 1, '#834837', '#b2d3ff', '#da9945'],
      ]) {
        for (let i = 0; i < count; i++) {
          const canvas = document.createElement('canvas');
          canvas.width = 480;
          canvas.height = 320;
          const g = canvas.getContext('2d');
          g.fillStyle = sky;
          g.fillRect(0, 0, 480, 320);
          g.fillStyle = accent;
          g.beginPath();
          g.arc(320 + i, 114, 61, 0, Math.PI * 2);
          g.fill();
          g.fillStyle = base;
          g.beginPath();
          g.moveTo(0, 182);
          g.quadraticCurveTo(115, 110, 285, 210);
          g.lineTo(480, 153);
          g.lineTo(480, 320);
          g.lineTo(0, 320);
          g.fill();
          g.fillStyle = '#00000040';
          g.beginPath();
          g.moveTo(0, 217);
          g.quadraticCurveTo(170, 325, 480, 182);
          g.lineTo(480, 320);
          g.lineTo(0, 320);
          g.fill();
          const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
          files.items.add(new File([blob], label + '-' + (i + 1) + '.png', { type: 'image/png' }));
        }
      }
      input.files = files.files;
      input.dispatchEvent(new Event('change', { bubbles: true }));
    });
    await checkCount(6);
    await page.locator('.progress-card').waitFor({ state: 'hidden' });
    const search = page.getByRole('searchbox');
    await search.fill('独立');
    await checkCount(1);
    await button('相似图查重').click();
    await button('严格').click();
    await button('开始扫描').click();
    await page.getByText('没有找到相似图片').waitFor();
    await button('重新设置').click();
    await page.getByLabel('扫描范围').selectOption('all');
    // Hold one worker request so the cancel path also runs on fast machines.
    await page.evaluate(() => {
      const send = Worker.prototype.postMessage;
      Worker.prototype.postMessage = function (...args) {
        if (args[0]?.sensitivity) {
          Worker.prototype.postMessage = send;
          return;
        }
        return send.apply(this, args);
      };
    });
    await button('开始扫描').click();
    await page.getByRole('progressbar', { name: '扫描进度' }).waitFor();
    await button('取消扫描').click();
    assert.equal(await page.getByLabel('扫描范围').inputValue(), 'all');
    assert.equal(await button('严格').getAttribute('aria-pressed'), 'true');
    await button('均衡').click();
    await button('开始扫描').click();
    await page.locator('.scan.reviewing').waitFor();
    await page.getByText('第 1 / 2 组').waitFor();
    await page.keyboard.press('ArrowDown');
    await page.getByText('第 2 / 2 组').waitFor();
    await page.keyboard.press('ArrowUp');
    await page.getByText('第 1 / 2 组').waitFor();
    if (!(await page.locator('.scan-strip').count())) await button('下一组').click();
    await page.locator('.scan-strip').waitFor();
    const firstName = await page.locator('.scan-card b').last().textContent();
    await page.keyboard.press('ArrowRight');
    assert.notEqual(await page.locator('.scan-card b').last().textContent(), firstName);
    await page.keyboard.press('c');
    await page.locator('.compare-stage').waitFor();
    await page.keyboard.press('Space');
    await page.locator('.compare-stage.overlap').waitFor();
    await page.keyboard.press('Escape');
    await page.locator('.compare-stage').waitFor({ state: 'hidden' });
    await button('勾选当前候选图').click();
    await button('保留右图').click();
    assert(await button('合并 0 张').isDisabled());
    await button('勾选当前候选图').click();
    await shot('scan-review');
    await page.setViewportSize({ width: 390, height: 790 });
    await shot('scan-narrow');
    assert(await page.locator('.scan.reviewing').evaluate((e) => e.scrollWidth <= e.clientWidth));
    await page.setViewportSize({ width: 1260, height: 860 });
    await button('合并 1 张').click();
    await button('返回检查').click();
    await button('合并 1 张').click();
    await button('确认合并').click();
    await page.locator('.scan-success').waitFor();
    assert.equal(await page.locator('.scan-strip').count(), 0);
    assert.equal(await page.locator('.sidebar-bottom .nav-link small').textContent(), '1');
    await button('撤销').click();
    await page.locator('.scan-strip').waitFor();
    assert.equal(await page.locator('.sidebar-bottom .nav-link small').textContent(), '0');
    await button('完成').click();
    await search.clear();
    await checkCount(6);
    await button('切换到深色').click();
    await button('相似图查重').click();
    await button('宽松').click();
    await button('开始扫描').click();
    await page.locator('.scan.reviewing').waitFor();
    await shot('scan-dark');
    await button('勾选当前候选图').click();
    await button('合并 1 张').click();
    await button('确认合并').click();
    await page.locator('.scan-success').waitFor();
    await button('完成').click();
    await checkCount(5);
    await page.keyboard.press('Control+z');
    await checkCount(6);
    assert.deepEqual(errors, []);
    console.log('Offline duplicate scan, original comparison, confirmation and undo passed.');
  } finally {
    await context.close();
  }
}
