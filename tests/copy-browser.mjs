// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

// Retain a real OPFS destination in the isolated profile while making the
// default store unavailable. Pause the picker and writes at precise boundaries.
export async function copyBrowser(context, local, original) {
  const page = await context.newPage();
  await page.addInitScript(() => {
    const root = navigator.storage.getDirectory.bind(navigator.storage);
    const directory = async () => (await root()).getDirectoryHandle(window.mode, { create: true });
    localStorage.setItem('qitu.browser.storage', 'opfs');
    Object.defineProperty(navigator.storage, 'getDirectory', {
      value: () => (window.restored ? directory() : undefined),
    });
    const wait = () =>
      new Promise(
        (resolve) =>
          (window.release = () => {
            delete window.release;
            resolve();
          }),
      );
    window.showDirectoryPicker = async () => {
      // Deliberately re-enter before React can commit the busy state.
      const key = new KeyboardEvent('keydown', { key: 'o', ctrlKey: true, cancelable: true });
      window.dispatchEvent(key);
      window.immediate = key.defaultPrevented;
      if (window.mode === 'cancel') {
        await wait();
        throw new DOMException('取消', 'AbortError');
      }
      return directory();
    };
    const create = FileSystemFileHandle.prototype.createWritable;
    FileSystemFileHandle.prototype.createWritable = async function (...args) {
      if (this.name.endsWith('.png') && !window.copied) {
        await wait();
        if (window.mode === 'failed') throw new Error('模拟写入失败');
        window.copied = true;
      }
      return create.apply(this, args);
    };
    FileSystemDirectoryHandle.prototype.queryPermission = async () => 'prompt';
    FileSystemDirectoryHandle.prototype.requestPermission = async () => {
      await wait();
      return 'granted';
    };
  });
  const manager = page.getByTitle('切换或备份素材库');
  const select = async (label, mode) => {
    if (mode) await page.evaluate((value) => (window.mode = value), mode);
    await manager.click();
    await page.getByText(label, { exact: true }).click();
  };
  const loading = page.locator('.loading[role=status]');
  const paused = async () => {
    await page.waitForFunction(() => window.release !== undefined);
    await loading.waitFor();
    await page.locator('.workspace[inert][aria-busy=true]').waitFor();
  };
  const release = async () => {
    await page.evaluate(() => window.release());
    await loading.waitFor({ state: 'detached' });
  };
  const dismiss = () => page.getByRole('button', { name: '知道了' }).click();
  const focused = (locator) => locator.evaluate((el) => el === document.activeElement);
  const input = page.locator('input[aria-label="选择文件"]');
  const first = { name: '临时作品.png', mimeType: 'image/png', buffer: original };
  const favorite = page.locator('.asset-like.on');
  const asset = page.locator('.asset');
  const note = page.getByLabel('备注', { exact: true });
  const choosers = [];
  page.on('filechooser', (chooser) => choosers.push(chooser));
  await page.goto(local);
  await dismiss();
  await page.evaluate(() => (window.mode = 'cancel'));
  const disk = page.getByRole('button', { name: '使用本地文件夹存储' });
  await disk.click();
  await paused();
  assert(await page.evaluate(() => window.immediate));
  await release();
  assert(await focused(disk));
  await page.locator('.demo-link').click();
  await page.locator('.banner button').click();
  await page.locator('.welcome').waitFor();
  await input.setInputFiles(first);
  await asset.click();
  await page.locator('.progress-card').waitFor({ state: 'hidden' });
  await note.fill('需要保留的备注');
  await note.blur();

  const copy = '复制素材库到文件夹';
  await select(copy, 'cancel');
  await paused();
  await release();
  assert(await focused(manager));
  assert.equal(await page.locator('.global-error').count(), 0);
  await page.keyboard.press('f');
  await favorite.waitFor();

  // Dispatch real shortcuts plus synthetic OS input on both the overlay and
  // the underlying workspace. A late file-picker result must also be ignored.
  const second = {
    name: '不应提前导入.png',
    mimeType: 'image/png',
    buffer: Buffer.from(
      await page.evaluate(() => {
        const canvas = document.createElement('canvas');
        canvas.width = 61;
        return canvas.toDataURL().split(',')[1];
      }),
      'base64',
    ),
  };
  for (const mode of ['failed', 'success']) {
    await select(copy, mode);
    await paused();
    for (const key of ['Tab', 'f', '5', 'Control+z', 'Control+o', 'Control+j', 'F2', 'Delete'])
      await page.keyboard.press(key);
    await input.setInputFiles(second);
    assert(
      await page.evaluate((bytes) => {
        const data = new DataTransfer();
        data.items.add(new File([bytes], '其他来源.png', { type: 'image/png' }));
        const options = {
          bubbles: true,
          cancelable: true,
          dataTransfer: data,
          clipboardData: data,
        };
        const blocked = ['.workspace', '.loading'].every((selector) => {
          const node = document.querySelector(selector);
          return (
            !node.dispatchEvent(new ClipboardEvent('paste', options)) &&
            ['dragenter', 'dragover', 'drop'].every(
              (type) => !node.dispatchEvent(new DragEvent(type, options)),
            )
          );
        });
        return (
          blocked &&
          !document.activeElement.closest('.workspace') &&
          !window.dispatchEvent(new Event('beforeunload', { cancelable: true }))
        );
      }, second.buffer),
    );
    assert.equal(await input.inputValue(), '');
    assert.equal(choosers.length, 0);
    assert.equal(await page.locator('dialog[open], .progress-card, .drop-overlay').count(), 0);
    assert.equal(await favorite.count(), 1);
    assert.equal(await asset.count(), 1);
    await release();
    if (mode === 'failed') {
      await page.locator('.global-error').filter({ hasText: '模拟写入失败' }).waitFor();
      assert(await focused(manager));
      await page.locator('.banner.warning').waitFor();
      await dismiss();
      assert.equal(await note.inputValue(), '需要保留的备注');
    }
  }
  await page.locator('.banner.warning').waitFor({ state: 'detached' });
  await favorite.waitFor();
  await asset.click();
  assert.equal(await note.inputValue(), '需要保留的备注');
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    page.locator('.inspector').getByText('导出原文件', { exact: true }).click(),
  ]);
  assert.deepEqual(await readFile(await download.path()), original);
  await page.keyboard.press('f');
  await favorite.waitFor({ state: 'detached' });
  const [chooser] = await Promise.all([
    page.waitForEvent('filechooser'),
    page.keyboard.press('Control+o'),
  ]);
  await chooser.setFiles(second);
  await asset.nth(1).waitFor();
  await page.locator('.progress-card').waitFor({ state: 'hidden' });

  // Re-authorize the stored handle after a fresh load. Then reopen the same
  // test directory using the browser and disk routes.
  await page.reload();
  await dismiss();
  await page.locator('.banner button').first().click();
  await paused();
  await page.keyboard.press('Control+o');
  await release();
  await asset.nth(1).waitFor();
  assert.equal(choosers.length, 1);
  assert.equal(await favorite.count(), 0);
  await page.evaluate(() => (window.restored = true));
  await select('打开浏览器素材库', 'success');
  await manager.filter({ hasText: '浏览器' }).waitFor();
  await select('新建或打开本地库');
  await manager.filter({ hasText: '本地文件夹' }).waitFor();
  assert.equal(await asset.count(), 2);
  await page.close();
  console.log('临时库切换、取消、复制失败与恢复、快捷键、粘贴、拖放、焦点和重新授权通过');
}
