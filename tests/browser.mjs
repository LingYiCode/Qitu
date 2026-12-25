// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { mkdir } from 'node:fs/promises';
import { resolve, join, delimiter } from 'node:path';
import { pathToFileURL } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';
import { chromium } from 'playwright';
import { scanBrowser } from './scan-browser.mjs';

// The only files and data opened by this suite live in its isolated browser context.
function pixel(r, g, b) {
  function chunk(type, data) {
    const header = Buffer.alloc(8);
    header.writeUInt32BE(data.length);
    header.write(type, 4);
    const end = Buffer.alloc(4);
    end.writeUInt32BE(crc32(Buffer.concat([header.subarray(4), data])));
    return Buffer.concat([header, data, end]);
  }
  const ihdr = Buffer.from([0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(Buffer.from([0, r, g, b]))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const windows =
  process.platform === 'win32'
    ? [process.env.ProgramFiles, process.env['ProgramFiles(x86)'], process.env.LOCALAPPDATA]
        .filter(Boolean)
        .flatMap((dir) => [
          join(dir, 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
          join(dir, 'Google', 'Chrome', 'Application', 'chrome.exe'),
        ])
    : [];
const executablePath = [
  process.env.QITU_BROWSER,
  ...windows,
  '/usr/bin/chromium',
  '/usr/bin/google-chrome',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
].find((file) => file && existsSync(file));
// A minimal WSL image may keep Chromium libraries and fonts in the project cache.
const env = { ...process.env };
const libs = resolve('.qitu-tools/sysroot/usr/lib/x86_64-linux-gnu');
if (process.platform === 'linux' && existsSync(libs)) {
  env.LD_LIBRARY_PATH = [libs, env.LD_LIBRARY_PATH].filter(Boolean).join(delimiter);
  const fonts = resolve('.qitu-tools/fonts.conf');
  if (existsSync(fonts)) env.FONTCONFIG_FILE = fonts;
}
const browser = await chromium.launch({ executablePath, headless: true, env });
try {
  const context = await browser.newContext({
    viewport: { width: 1440, height: 900 },
    acceptDownloads: true,
    offline: true,
  });
  const page = await context.newPage();
  page.setDefaultTimeout(15000);
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('request', (req) => {
    if (/^https?:/.test(req.url())) errors.push('Network request: ' + req.url());
  });
  page.on('console', (msg) => {
    if (msg.type() === 'error') errors.push(msg.text());
  });
  const shots = 'dist/checks';
  await mkdir(shots, { recursive: true });
  const shot = (name) =>
    page.screenshot({ path: shots + '/' + name + '.png', animations: 'disabled' });
  const button = (name) => page.getByRole('button', { name, exact: true });
  const count = async (n) =>
    page.waitForFunction(
      (n) => document.querySelector('.item-count')?.textContent === String(n),
      n,
    );
  const first = page.locator('.asset').first();
  await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
  await page.locator('.welcome').waitFor();
  await page.waitForFunction(() =>
    [...document.querySelectorAll('.welcome-art img')].every((img) => img.naturalWidth > 0),
  );
  await shot('empty');
  await button('先逛逛示例库').click();
  await count(16);
  await first.locator('img').waitFor();
  await first.click();
  await page.locator('.inspector .name-input').waitFor();
  await button('自适应').click();
  await page.locator('.justified .asset').first().waitFor();
  await first.hover();
  const slider = page.getByRole('slider', { name: '缩略图大小' });
  const originalSize = Number(await slider.inputValue());
  await page.keyboard.down('Alt');
  await page.mouse.wheel(0, -120);
  await page.keyboard.up('Alt');
  await page.waitForFunction(
    (prev) => Number(document.querySelector('[aria-label="缩略图大小"]').value) > prev,
    originalSize,
  );
  await shot('justified');
  await button('瀑布流').click();
  await page.locator('.masonry').waitFor();
  await shot('library');
  await first.click();
  await page.keyboard.press('Space');
  await page.locator('dialog.preview[open]').waitFor();
  await page.keyboard.press('ArrowRight');
  await page.getByText('2 / 16', { exact: true }).waitFor();
  await page.keyboard.press('c');
  const canvas = page.locator('.preview-canvas');
  await page.locator('.mark-overlay.drawing').waitFor();
  const box = await canvas.boundingBox();
  await page.mouse.move(box.x + box.width * 0.74, box.y + box.height * 0.67);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.32, box.y + box.height * 0.24, { steps: 5 });
  await page.mouse.up();
  const noteInput = page.getByLabel('标注内容');
  await noteInput.fill('顶部构图待定');
  await noteInput.press('Control+Enter');
  const rect = page.locator('.mark-rect');
  await rect.waitFor();
  const verifyRegion = async () => {
    const bounds = await canvas.boundingBox();
    const note = await rect.boundingBox();
    assert(Math.abs((note.x - bounds.x) / bounds.width - 0.32) < 0.01);
    assert(Math.abs(note.width / bounds.width - 0.42) < 0.01);
  };
  await verifyRegion();
  await button('放大').click();
  await verifyRegion();
  await rect.click();
  await page.locator('.mark-banner').getByText('顶部构图待定').waitFor();
  await button('编辑标注').click();
  await noteInput.fill('留意海报标题的留白');
  await button('保存标注').click();
  await page.locator('.mark-banner').getByText('留意海报标题的留白').waitFor();
  await shot('mark');
  await button('关闭标注').click();
  await button('适应窗口').click();
  await shot('preview');
  await page.keyboard.press('i');
  await page.locator('dialog.preview .inspector').waitFor();
  await page.keyboard.press('i');
  await page.locator('dialog.preview .inspector').waitFor({ state: 'hidden' });
  await page.keyboard.press('Escape');
  await page.locator('dialog.preview').waitFor({ state: 'hidden' });
  const search = page.getByRole('searchbox');
  await search.fill('标题的留白');
  await count(1);
  await first.click();
  await page.locator('.inspector .mark-label').click();
  await page.locator('.mark-banner').getByText('留意海报标题的留白').waitFor();
  await verifyRegion();
  await button('关闭预览').click();
  await search.clear();
  await count(16);
  await button('搜索范围').click();
  const popup = page.locator('.floating');
  await popup.getByRole('button', { name: '名称', exact: true }).click();
  await search.fill('(山谷 OR 森林) -海报');
  await count(2);
  await search.fill('海报');
  await count(0);
  await button('搜索范围').click();
  await popup.getByRole('button', { name: '全部字段', exact: true }).click();
  await search.fill('海报');
  await count(2);
  await search.press('Enter');
  await page.locator('dialog.preview[open]').waitFor();
  await page.keyboard.press('a');
  await page.locator('.advance[aria-pressed="true"]').waitFor();
  await page.keyboard.press('4');
  await page.getByText('2 / 2', { exact: true }).waitFor();
  await page.locator('dialog.preview .toast').waitFor();
  await page.keyboard.press('Control+z');
  await page.locator('dialog.preview .toast').filter({ hasText: '已撤销' }).waitFor();
  await page.keyboard.press('Escape');
  await search.press('ArrowDown');
  await page.locator('.asset[aria-selected="true"][aria-posinset="1"]').waitFor();
  await search.clear();
  await count(16);
  await button('筛选').click();
  await page.locator('.filter-panel').getByRole('button', { name: '5 星' }).click();
  await count(4);
  await page.keyboard.press('Escape');
  await button('清除筛选').click();
  await count(16);
  await page.locator('.sidebar [data-import-tag="海报"]').click({ button: 'right' });
  await count(14);
  await page.locator('.sidebar .tag.excluded').waitFor();
  await button('清除筛选').click();
  await count(16);
  await button('筛选').click();
  await page.getByLabel('标签匹配方式').selectOption('any');
  await popup.getByText('日落', { exact: true }).click();
  await popup.getByText('森林', { exact: true }).click();
  await count(2);
  await popup.getByText('高级筛选', { exact: true }).click();
  await page.getByLabel('字段 1').selectOption('rating');
  await page.getByLabel('值 1').fill('5');
  await page.getByText('匹配 1 项素材', { exact: true }).waitFor();
  await button('添加条件').click();
  await page.getByLabel('值 2').fill('森林');
  await page.getByLabel('组合条件').selectOption('any');
  await page.getByText('匹配 2 项素材', { exact: true }).waitFor();
  await shot('rules');
  await button('保存为智能文件夹').click();
  await page.locator('dialog.dialog input').fill('风景备选');
  await button('确定').click();
  await page.locator('dialog.dialog').waitFor({ state: 'hidden' });
  await button('清除筛选').click();
  await count(16);
  await page.locator('.sidebar').getByText('风景备选', { exact: true }).click();
  await count(2);
  await button('清除筛选').click();
  await count(16);
  await first.click();
  await page.locator('.inspector').getByText('查找相似素材', { exact: true }).click();
  await count(15);
  await button('清除筛选').click();
  await count(16);
  await page.keyboard.press('j');
  const jump = page.getByRole('combobox', { name: '查找分类' });
  await jump.fill('#hai bao');
  await page.locator('.jump-list').getByText('海报', { exact: true }).waitFor();
  await jump.press('Enter');
  await count(2);
  await button('快速切换 (J)').click();
  await jump.fill('/pmsj');
  await page.locator('.jump-list').getByText('平面设计', { exact: true }).waitFor();
  await shot('jump');
  await jump.press('Enter');
  await count(4);
  await page.locator('.sidebar .nav-link').filter({ hasText: '全部素材' }).first().click();
  await count(16);
  await first.click();
  await page.keyboard.press('Shift+j');
  await jump.fill('#hb');
  await jump.press('Enter');
  await page.locator('.inspector .chip').filter({ hasText: '海报' }).waitFor();
  await page.keyboard.press('Control+z');
  await page.locator('.inspector .chip').filter({ hasText: '海报' }).waitFor({ state: 'hidden' });
  await page.keyboard.press('Escape');
  await button('列表').click();
  await button('切换到深色').click();
  await shot('list-dark');
  await button('网格').click();
  await button('返回我的素材库').click();
  await page.locator('.welcome').waitFor();
  const fileInput = page.locator('input[aria-label="选择文件"]');
  const green = { name: '竹叶.png', mimeType: 'image/png', buffer: pixel(22, 170, 70) };
  const blue = { name: '图案.png', mimeType: 'image/png', buffer: pixel(22, 78, 201) };
  await fileInput.setInputFiles([green, blue, { ...green, name: '相同内容.png' }]);
  await count(2);
  await page.locator('.progress-card').waitFor({ state: 'hidden' });
  const leaf = page.getByRole('option', { name: '竹叶' });
  await leaf.click();
  await page.keyboard.press('5');
  await leaf.locator('.score').waitFor();
  await page.keyboard.press('f');
  await leaf.locator('.asset-like.on').waitFor();
  const tag = page.getByRole('textbox', { name: '添加标签' });
  await tag.fill('植物');
  await tag.press('Enter');
  await page.locator('.inspector .chip').filter({ hasText: '植物' }).waitFor();
  await search.fill('植物');
  await count(1);
  await search.clear();
  await count(2);
  await leaf.click();
  await page.keyboard.press('Delete');
  await count(1);
  await page.keyboard.press('Control+z');
  await count(2);
  await page.keyboard.press('Control+a');
  await page.locator('.selection-bar').waitFor();
  await page.keyboard.press('F2');
  await page.getByLabel('名称格式').fill('画册-%NNN');
  await page.getByLabel('起始编号').fill('12');
  await page.locator('.rename-preview').getByText('画册-013').waitFor();
  await button('替换文字').click();
  await page.getByLabel('查找文字').fill('叶');
  await page.getByLabel('替换为').fill('子');
  await page.locator('.rename-preview').getByText('竹子').waitFor();
  await button('格式命名').click();
  await shot('rename');
  await button('重命名 2 项').click();
  await page.getByRole('option', { name: '画册-012' }).waitFor();
  await page.keyboard.press('Control+z');
  await leaf.waitFor();
  await page.keyboard.press('c');
  await page.locator('.compare-stage').waitFor();
  await page.keyboard.press('Space');
  await page.locator('.compare-stage.overlap').waitFor();
  await button('交换两张图片').click();
  await page.keyboard.press('Escape');
  await page.locator('.compare-stage').waitFor({ state: 'hidden' });
  await page.keyboard.press('Escape');
  // Import the same bytes directly to a folder, then to a tag. The originals stay deduplicated.
  await page.locator('.group-heading button[aria-label="新建文件夹"]').click();
  await page.locator('dialog input').fill('工作区');
  await button('确定').click();
  async function dropFile(selector, file) {
    await page.locator(selector).evaluate(
      (target, bytes) => {
        const dataTransfer = new DataTransfer();
        dataTransfer.items.add(
          new File([new Uint8Array(bytes)], '拖入.png', { type: 'image/png' }),
        );
        for (const type of ['dragenter', 'dragover', 'drop']) {
          target.dispatchEvent(
            new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer }),
          );
        }
      },
      [...file.buffer],
    );
    await page.locator('.progress-card').waitFor({ state: 'hidden' });
  }
  await dropFile('[data-import-folder]', green);
  await count(1);
  await leaf.waitFor();
  await dropFile('[data-import-tag="植物"]', blue);
  await count(2);
  await page.locator('.sidebar .nav-link').filter({ hasText: '全部素材' }).first().click();
  await count(2);
  if (await page.locator('.storage-status').getByText('浏览器素材库').count()) {
    await page.reload();
    await count(2);
    await leaf.locator('.asset-like.on').waitFor();
  }
  await page.setViewportSize({ width: 390, height: 790 });
  await page.locator('.sidebar').waitFor({ state: 'hidden' });
  await shot('compact');
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await page.setViewportSize({ width: 1440, height: 850 });
  await page.locator('.license-link').click();
  const rust = await page.locator('meta[name="qitu-engine"]').getAttribute('content');
  await page
    .getByText(
      rust === 'rust-wasm' ? '视觉检索引擎 · Rust / WebAssembly' : '视觉检索引擎 · TypeScript',
    )
    .waitFor();
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    button(/下载本版本完整源码/).click(),
  ]);
  assert.equal(download.suggestedFilename(), 'Qitu-source.zip');
  await page.keyboard.press('Escape');
  if (process.argv.includes('--bench')) {
    await page.getByRole('button', { name: '网格', exact: true }).click();
    const files = Array.from({ length: 500 }, (_, n) => ({
      name: '测试-' + n + '.png',
      mimeType: 'image/png',
      buffer: pixel(140, n >> 8, n & 255),
    }));
    const start = performance.now();
    await fileInput.setInputFiles(files);
    await count(502);
    const duration = performance.now() - start;
    const result = await page.evaluate(async () => {
      const scroller = document.querySelector('.viewport');
      const frame = () => new Promise(requestAnimationFrame);
      const samples = [];
      let prev = await frame(),
        maxNodes = 0;
      for (let i = 0; i < 120; i++) {
        scroller.scrollTop = ((scroller.scrollHeight - scroller.clientHeight) * i) / 119;
        const now = await frame();
        samples.push(now - prev);
        prev = now;
        maxNodes = Math.max(maxNodes, document.querySelectorAll('.asset').length);
      }
      return { scrollFrameP95: samples.sort((a, b) => a - b)[113], maxNodes };
    });
    console.log('500 个 1×1 PNG 端到端导入耗时 (ms)', Math.round(duration), result);
    assert(result.maxNodes < 150);
  }
  // Generate a silent, private video in Chromium. No media fixtures leave the browser.
  await fileInput.evaluate(async (input) => {
    const canvas = document.createElement('canvas');
    canvas.width = 160;
    canvas.height = 96;
    const ctx = canvas.getContext('2d');
    const stream = canvas.captureStream(20);
    const recorder = new MediaRecorder(stream, { mimeType: 'video/webm;codecs=vp8' });
    const result = new Promise((resolve) => (recorder.ondataavailable = (e) => resolve(e.data)));
    recorder.start();
    for (let i = 0; i < 16; i++) {
      ctx.fillStyle = 'rgb(' + i * 14 + ',86,180)';
      ctx.fillRect(0, 0, 160, 96);
      await new Promise((resolve) => setTimeout(resolve, 55));
    }
    recorder.stop();
    const video = await result;
    for (const track of stream.getTracks()) track.stop();
    const transfer = new DataTransfer();
    transfer.items.add(new File([video], '测试片段.webm', { type: 'video/webm' }));
    input.files = transfer.files;
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await page.locator('.progress-card').waitFor({ state: 'hidden' });
  await search.fill('测试片段');
  await count(1);
  await search.press('Enter');
  const player = page.locator('.preview video');
  await page.waitForFunction(() => document.querySelector('.preview video')?.readyState >= 2);
  await player.evaluate((v) => (v.currentTime = 0.32));
  await page.waitForFunction(() => document.querySelector('.preview video')?.currentTime >= 0.3);
  await button('添加视频笔记 (C)').click();
  await noteInput.fill('检查转场的时间');
  await button('保存标注').click();
  await button('关闭预览').click();
  await search.fill('检查转场');
  await count(1);
  await first.click();
  await page.locator('.inspector .mark-label').click();
  await page.waitForFunction(() => document.querySelector('.preview video')?.currentTime >= 0.3);
  assert(await player.evaluate((v) => v.paused && v.currentTime < 0.35));
  await button('关闭预览').click();
  await scanBrowser(browser, shots);
  assert.deepEqual(errors, []);
  console.log('Offline interaction checks passed. Screenshots in ' + shots);
} finally {
  await browser.close();
}
