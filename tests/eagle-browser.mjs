// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, readdir, rename, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { chromium } from 'playwright';
import { chromiumOptions } from './chromium.mjs';

const libraryName = '迁入 演示.library';
const group = '迁入 演示 (Eagle)';
const source = 'https://example.invalid/gallery/original';

async function fixture(page, dir) {
  const [original, other, thumbnail, deleted] = (
    await page.evaluate(() =>
      ['#204384', '#bb5422', '#fe8220', '#087651'].map((color, i) => {
        const canvas = document.createElement('canvas');
        canvas.width = i === 2 ? 8 : 96;
        canvas.height = i === 2 ? 6 : 72;
        const context = canvas.getContext('2d');
        context.fillStyle = color;
        context.fillRect(0, 0, canvas.width, canvas.height);
        context.clearRect(4, 3, 1, 1);
        return canvas.toDataURL('image/png').split(',')[1];
      }),
    )
  ).map((s) => Buffer.from(s, 'base64'));
  const folders = [
    { id: 'design', name: '设计', children: [{ id: 'poster', name: '海报' }] },
    { id: 'art', name: '插画' },
    { id: 'archive', name: '归档' },
  ];
  await mkdir(dir, { recursive: true });
  await writeFile(join(dir, 'metadata.json'), JSON.stringify({ folders }));
  async function item(id, info, files) {
    const path = join(dir, 'images', id + '.info');
    await mkdir(path, { recursive: true });
    await writeFile(join(path, 'metadata.json'), JSON.stringify({ id, ext: 'png', ...info }));
    for (const [file, bytes] of Object.entries(files)) await writeFile(join(path, file), bytes);
  }
  const shared = {
    name: '月色',
    url: source,
    star: 4,
    annotation: '山谷中的月光',
    size: original.length,
  };
  await item(
    'A1',
    { ...shared, tags: ['月亮', '海边'], folders: ['poster', 'art'] },
    { '改过名的原件.PNG': original, 'thumbnail_01.png': thumbnail },
  );
  await item(
    'A2',
    { ...shared, tags: ['配色', '海边'], folders: ['art', 'archive'] },
    { '同字节副本.png': original, '月色_thumbnail.png': thumbnail },
  );
  await item('B', { name: '黎明', rating: 2, note: '补拍' }, { '黎明.png': other });
  await item('C', { name: '删除项', isDeleted: true }, { '删除项.png': deleted });
  await item(
    'D',
    { name: '书签', ext: 'url' },
    { '书签.url': source, '书签_thumbnail.png': thumbnail },
  );
  await item('E', { name: '缺原件' }, { 'thumbnail_02.png': thumbnail });
  return { original, other };
}

async function snapshot(dir) {
  const entries = ['.', ...(await readdir(dir, { recursive: true })).sort()];
  return Promise.all(
    entries.map(async (entry) => {
      const path = join(dir, entry);
      const info = await stat(path);
      return [entry, info.mtimeMs, info.isFile() ? await readFile(path) : null];
    }),
  );
}

async function migrate(page, dir, expected) {
  await page.getByRole('button', { name: '更多导入选项' }).click();
  const [chooser] = await Promise.all([
    page.waitForEvent('filechooser'),
    page.getByRole('button', { name: '从 Eagle 资源库迁入' }).click(),
  ]);
  assert.equal(await chooser.element().getAttribute('aria-label'), '选择 Eagle 资源库目录');
  assert(await chooser.element().evaluate((input) => input.webkitdirectory));
  await chooser.setFiles(dir);
  await page.locator('.toast').getByText(expected, { exact: true }).waitFor();
  await page.locator('.progress-card').waitFor({ state: 'hidden' });
  assert.equal(await page.locator('.item-count').textContent(), '2');
  assert.equal(await page.locator('.asset').count(), 2);
}

async function details(page, name, note, rating) {
  await page.getByRole('option', { name, exact: true }).click();
  const panel = page.locator('.inspector');
  assert.equal(await panel.getByLabel('素材名称').inputValue(), name);
  assert.equal(await panel.getByLabel('备注').inputValue(), note);
  assert.equal(
    await panel.getByRole('button', { name: rating + ' 星' }).getAttribute('aria-pressed'),
    'true',
  );
  const paths = await panel.locator('.folder-link span').allTextContents();
  if (name === '黎明') {
    assert.deepEqual(paths, [group]);
  } else {
    assert.equal(await panel.getByLabel('粘贴来源网址').inputValue(), source);
    assert.deepEqual(
      (await panel.locator('.chip').allTextContents()).sort(),
      ['月亮', '配色', '海边'].sort(),
    );
    assert.deepEqual(
      paths.sort(),
      ['设计 / 海报', '插画', '归档'].map((part) => group + ' / ' + part).sort(),
    );
  }
  return panel;
}

async function exported(page, name, bytes) {
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    page.locator('.inspector').getByRole('button', { name: '导出原文件' }).click(),
  ]);
  assert.equal(download.suggestedFilename(), name + '.png');
  assert.deepEqual(await readFile(await download.path()), bytes);
}

export async function eagleBrowser() {
  const root = await mkdtemp(join(tmpdir(), 'qitu-eagle-'));
  const dir = join(root, 'source', libraryName);
  const errors = [];
  let context;
  async function open() {
    context = await chromium.launchPersistentContext(join(root, 'profile'), {
      ...chromiumOptions(),
      offline: true,
      acceptDownloads: true,
      viewport: { width: 1440, height: 900 },
    });
    context.setDefaultTimeout(12000);
    context.on('request', (req) => {
      if (/^https?:/i.test(req.url())) errors.push(req.url());
    });
    const page = await context.newPage();
    page.on('pageerror', (error) => errors.push(error.message));
    page.on('console', (message) => {
      if (message.type() === 'error') errors.push(message.text());
    });
    await page.goto(pathToFileURL(resolve('dist/Qitu.html')).href);
    return page;
  }
  try {
    const page = await open();
    await page.locator('.welcome').waitFor();
    const { original, other } = await fixture(page, dir);
    const before = await snapshot(dir);
    await migrate(page, dir, '已导入 2 项 · 重复 1 · 跳过 3');
    const panel = await details(page, '月色', '山谷中的月光', 4);

    // Re-importing must preserve the local edits and keep both originals unique.
    const title = panel.getByLabel('素材名称');
    await title.fill('本地月色');
    await title.press('Enter');
    await page.getByRole('option', { name: '本地月色' }).waitFor();
    await panel.getByLabel('备注').fill('本地修改');
    await panel.getByLabel('备注').press('Control+Enter');
    await panel.getByRole('button', { name: '5 星' }).click();
    await panel.locator('.rating [aria-label="5 星"][aria-pressed="true"]').waitFor();
    await migrate(page, dir, '已导入 0 项 · 重复 3 · 跳过 3');
    await context.close();
    assert.deepEqual(await snapshot(dir), before);

    // Disconnect the synthetic source before reopening the same browser profile.
    await rename(join(root, 'source'), join(root, 'offline'));
    const reopened = await open();
    await details(reopened, '本地月色', '本地修改', 5);
    await exported(reopened, '本地月色', original);
    await details(reopened, '黎明', '补拍', 2);
    await exported(reopened, '黎明', other);
    assert.deepEqual(await snapshot(join(root, 'offline', libraryName)), before);
    assert.deepEqual(errors, []);
    console.log(
      'Eagle 合成目录迁入通过 · 2 项原件、1 项重复、3 项跳过，重导入新增 0 项，重启导出字节一致',
    );
  } finally {
    await context?.close();
    await rm(root, { recursive: true, force: true, maxRetries: 3 });
  }
}

if (import.meta.main) await eagleBrowser();
