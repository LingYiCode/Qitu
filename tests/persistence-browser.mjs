// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { build } from 'esbuild';
import { chromium } from 'playwright';
import { localServer } from '../scripts/serve.mjs';

// Use a fresh profile. All mutations (including deliberate corruption) are
// confined to the temporary profile, never a user's Chromium installation.
const env = { ...process.env };
const libs = resolve('.qitu-tools/sysroot/usr/lib/x86_64-linux-gnu');
if (process.platform === 'linux' && existsSync(libs)) {
  env.LD_LIBRARY_PATH = [libs, env.LD_LIBRARY_PATH].filter(Boolean).join(delimiter);
  const fonts = resolve('.qitu-tools/fonts.conf');
  if (existsSync(fonts)) env.FONTCONFIG_FILE = fonts;
}
const html = resolve('dist/Qitu.html');
const server = localServer(await readFile(html));
await new Promise((resolve, reject) =>
  server.once('error', reject).listen(0, '127.0.0.1', resolve),
);
const local = 'http://127.0.0.1:' + server.address().port + '/';
const addresses = [pathToFileURL(html).href, local];
const root = await mkdtemp(join(tmpdir(), 'qitu-browser-'));
const inputPath = join(root, '验证重开.png');
const errors = [];
let original;

async function launch() {
  const context = await chromium.launchPersistentContext(join(root, 'profile'), {
    executablePath: process.env.QITU_BROWSER,
    headless: true,
    env,
    acceptDownloads: true,
  });
  context.setDefaultTimeout(12000);
  await context.route(/^https?:/, (route) => {
    if (route.request().url() === local) return route.continue();
    errors.push(route.request().url());
    return route.abort();
  });
  context.on('page', (page) => page.on('pageerror', (e) => errors.push(e.message)));
  return context;
}

async function save(context, url) {
  const page = await context.newPage();
  await page.goto(url);
  await page.locator('.welcome').waitFor();
  const backend = await page.evaluate(() => localStorage.getItem('qitu.browser.storage'));
  assert(['opfs', 'indexeddb'].includes(backend));
  if (url === local) assert.equal(backend, 'opfs');
  if (!original) {
    original = Buffer.from(
      await page.evaluate(() => {
        const c = document.createElement('canvas');
        c.width = 42;
        c.height = 30;
        c.getContext('2d').fillRect(2, 4, 10, 20);
        return c.toDataURL().split(',')[1];
      }),
      'base64',
    );
    await writeFile(inputPath, original);
  }
  const picker = page.getByLabel('选择文件', { exact: true });
  await picker.setInputFiles(inputPath);
  await page.locator('.asset').waitFor();
  await picker.setInputFiles(inputPath);
  await page.locator('.progress-card').waitFor({ state: 'hidden' });
  const stale = await context.newPage();
  await stale.goto(url);
  await stale.locator('.asset').waitFor();
  await page.locator('.asset').click();
  await page.keyboard.press('f');
  await page.locator('.asset-like.on').waitFor();
  await stale.locator('.asset').click();
  await stale.keyboard.press('5');
  await stale.locator('.toast').filter({ hasText: '其他窗口' }).waitFor();
  assert.equal(await stale.locator('.asset .score').count(), 0);
  await stale.close();
  await page.getByRole('textbox', { name: '添加标签' }).fill('跨进程保存');
  await page.getByRole('textbox', { name: '添加标签' }).press('Enter');
  await page.locator('.inspector .chip').filter({ hasText: '跨进程保存' }).waitFor();
  await page.close();
  console.log(url.split(':')[0], backend, '导入、去重、过期窗口冲突和编辑通过');
  return backend;
}

async function reopen(context, url, backend) {
  const page = await context.newPage();
  await page.addInitScript(() => {
    window.qituReads = [];
    const transact = IDBDatabase.prototype.transaction;
    IDBDatabase.prototype.transaction = function (...args) {
      if (this.name === 'qitu-browser-library' && args[1] === 'readonly')
        window.qituReads.push([args[0]].flat());
      return transact.apply(this, args);
    };
  });
  await page.goto(url);
  await page.locator('.asset-like.on').waitFor();
  assert.equal(await page.locator('.item-count').textContent(), '1');
  assert.equal(await page.evaluate(() => localStorage.getItem('qitu.browser.storage')), backend);
  await page.waitForFunction(() => document.querySelector('.asset img')?.naturalWidth === 42);
  if (backend === 'indexeddb') {
    const reads = await page.evaluate(() => window.qituReads);
    assert.deepEqual(reads[0], ['metadata', 'assets']);
    assert(!reads.flat().includes('originals'));
  }
  await page.locator('.asset').click();
  await page.locator('.inspector .chip').filter({ hasText: '跨进程保存' }).waitFor();
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    page.locator('.inspector').getByText('导出原文件', { exact: true }).click(),
  ]);
  assert.deepEqual(await readFile(await download.path()), original);
  console.log(url.split(':')[0], backend, '重启后原件、缩略图、标签和收藏一致');
  return page;
}

// Exercise failed transactions and restoration using the same storage source
// as the application. This script is injected only into this isolated page.
async function transactionChecks(context) {
  const { outputFiles } = await build({
    stdin: {
      resolveDir: process.cwd(),
      contents: [
        "export {Library} from './src/storage/library.ts';",
        "export {IndexedStore} from './src/storage/indexed.ts';",
        "export {FolderStore,browserStore} from './src/storage/store.ts';",
        "export {emptyFilters} from './src/core/model.ts';",
      ].join('\n'),
    },
    write: false,
    bundle: true,
    platform: 'browser',
    format: 'iife',
    globalName: 'StorageTests',
  });
  const page = await context.newPage();
  await page.addInitScript({
    content: outputFiles[0].text + '\nglobalThis.StorageTests=StorageTests;',
  });
  await page.goto(local);
  await page.locator('.asset').waitFor();
  const result = await page.evaluate(async () => {
    const { Library, IndexedStore, FolderStore, browserStore, emptyFilters } = StorageTests;
    const root = await navigator.storage.getDirectory();
    const lib = new Library(await IndexedStore.open());
    const real = new Library(await browserStore());
    const item = [...real.catalog.assets.values()][0];
    const media = { original: await real.read(item), thumbnail: await real.read(item, true) };
    const incoming = { id: item.id, asset: item, media, path: ['样本'] };
    // The original has already been enqueued when the second put fails.
    let rolledBack = false;
    try {
      await lib.ingest([{ ...incoming, media: { ...media, thumbnail: () => {} } }]);
    } catch {
      rolledBack =
        !lib.hasContents &&
        (await lib.read(item).then(
          () => false,
          () => true,
        ));
    }
    await lib.ingest([incoming]);
    await lib.saveSmart('测试', { ...emptyFilters, tags: ['跨进程保存'] });
    // A previously unavailable OPFS root becomes accessible on a later run.
    // Even if localStorage was cleared, the existing database must win.
    const unused = await root.getDirectoryHandle('unused', { create: true });
    Object.defineProperty(navigator.storage, 'getDirectory', {
      configurable: true,
      value: async () => unused,
    });
    localStorage.removeItem('qitu.browser.storage');
    const fresh = new Library(await browserStore());
    const recovered =
      fresh.store instanceof IndexedStore &&
      localStorage.getItem('qitu.browser.storage') === 'indexeddb';
    delete navigator.storage.getDirectory;
    localStorage.setItem('qitu.browser.storage', 'opfs');
    const target = await root.getDirectoryHandle('copied', { create: true });
    await fresh.copyTo(new Library(await FolderStore.open(target)), () => {});
    const copy = new Library(await FolderStore.open(target));
    const originalMatches = (await copy.read(item)).size === media.original.size;
    const thumbMatches = (await copy.read(item, true)).size === media.thumbnail.size;
    await fresh.trash([item.id]);
    await fresh.purge([item.id]);
    const purged = new Library(await IndexedStore.open(true));
    const empty =
      purged.catalog.assets.size === 0 &&
      (await purged.read(item).then(
        () => false,
        () => true,
      )) &&
      (await purged.read(item, true).then(
        () => false,
        () => true,
      ));
    lib.store.close();
    fresh.store.close();
    purged.store.close();
    return {
      rolledBack,
      recovered,
      originalMatches,
      thumbMatches,
      empty,
      folder: copy.catalog.folders[0]?.name,
      smart: copy.catalog.smart[0]?.name,
    };
  });
  assert.deepEqual(result, {
    rolledBack: true,
    recovered: true,
    originalMatches: true,
    thumbMatches: true,
    empty: true,
    folder: '样本',
    smart: '测试',
  });
  await page.close();
  console.log('IndexedDB 整批回滚、复制到目录库、彻底删除与重开通过');
}

async function unavailable(context) {
  const page = await context.newPage();
  await page.addInitScript(() => {
    localStorage.removeItem('qitu.browser.storage');
    Object.defineProperty(navigator.storage, 'getDirectory', { value: undefined });
    Object.defineProperty(window, 'indexedDB', {
      get() {
        throw new DOMException('拒绝访问', 'SecurityError');
      },
    });
  });
  await page.goto(local);
  await page.locator('.global-error').filter({ hasText: '临时保存' }).waitFor();
  await page.locator('.welcome').waitFor();
  await page.close();
}

async function damaged(page, backend) {
  await page.evaluate(async (backend) => {
    if (backend === 'opfs') {
      const dir = await (await navigator.storage.getDirectory()).getDirectoryHandle('Qitu.library');
      const stream = await (await dir.getFileHandle('qitu.json')).createWritable();
      await stream.write('{"version":99}');
      await stream.close();
    } else {
      await new Promise((resolve, reject) => {
        const req = indexedDB.open('qitu-browser-library', 1);
        req.onsuccess = () => {
          const tx = req.result.transaction('metadata', 'readwrite');
          tx.objectStore('metadata').delete('header');
          tx.oncomplete = () => {
            req.result.close();
            resolve();
          };
          tx.onabort = () => reject(tx.error);
        };
        req.onerror = () => reject(req.error);
      });
    }
  }, backend);
  await page.reload();
  await page.locator('.global-error').filter({ hasText: '无法打开浏览器素材库' }).waitFor();
  assert.equal(await page.evaluate(() => localStorage.getItem('qitu.browser.storage')), backend);
  await page.close();
}

let context;
try {
  context = await launch();
  const choices = [];
  for (const url of addresses) choices.push(await save(context, url));
  await context.close();
  await rm(inputPath);
  context = await launch();
  const pages = [];
  for (const [i, url] of addresses.entries()) pages.push(await reopen(context, url, choices[i]));
  await transactionChecks(context);
  for (const [i, page] of pages.entries()) await damaged(page, choices[i]);
  await unavailable(context);
  assert.deepEqual(errors, []);
  console.log('损坏库保护和浏览器存储不可用提示通过');
} finally {
  await context?.close();
  server.close();
  await rm(root, { recursive: true, force: true });
}
