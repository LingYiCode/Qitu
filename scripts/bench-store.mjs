// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { mkdtemp, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { performance } from 'node:perf_hooks';
import { sample, TestDirectory } from '../tests/fixtures.mjs';
import { fileId } from '../src/core/media.ts';
import { Library } from '../src/storage/library.ts';
import { eachLimit, FolderStore } from '../src/storage/store.ts';

const count = Number(process.argv[2] || 512);
if (!Number.isInteger(count) || count < 1 || count > 4096) throw new Error('样本数应为 1 至 4096');
const path = await mkdtemp(join(process.cwd(), '.qitu-bench-'));
const root = new TestDirectory(path, '本地磁盘基准');
const now = () => performance.now();
const ms = (n) => n.toFixed(2) + ' ms';
try {
  console.log(
    'Node 文件系统适配器 · 当前工作盘 · ' + count + ' 份合成数据（原文件 128 KiB，缩略图 12 KiB）',
  );
  const lib = new Library(await FolderStore.open(root));
  const start = now();
  const rows = [];
  for (let i = 0; i < count; ) {
    const batch = Array.from({ length: Math.min(i ? 48 : 8, count - i) }, (_, j) => i + j);
    const prepared = [];
    await eachLimit(batch, 4, async (n) => {
      const bytes = Buffer.alloc(128 * 1024, n % 256);
      bytes.writeUInt32LE(n, 0);
      const original = new Blob([bytes]);
      const thumbnail = new Blob([bytes.subarray(0, 12 * 1024)]);
      const id = await fileId(original);
      const asset = sample(n, { id, size: original.size });
      prepared.push({
        id,
        asset,
        media: { original, thumbnail },
        path: ['测试', '第 ' + (n % 9) + ' 组'],
      });
      rows.push(asset);
    });
    const result = await lib.ingest(prepared);
    assert.equal(result.added, batch.length);
    i += batch.length;
    if (i <= 8) console.log('首批 ' + i + ' 项入库 ' + ms(now() - start));
  }
  const elapsed = now() - start;
  console.log('总写入 ' + ms(elapsed) + ' · ' + ((count * 1000) / elapsed).toFixed(1) + ' 项/秒');
  const edits = [];
  for (let i = 0; i < 40; i++) {
    const t = now();
    await lib.edit([rows[i % rows.length].id], '收藏', (a) => ({ favorite: !a.favorite }));
    edits.push(now() - t);
  }
  edits.sort((a, b) => a - b);
  console.log('单项修改 p50 ' + ms(edits[19]) + ' · p95 ' + ms(edits[37]));
  const open = now();
  const reopened = new Library(await FolderStore.open(root));
  assert.equal(reopened.catalog.assets.size, count);
  console.log('重开索引 ' + ms(now() - open));
  const read = now();
  await eachLimit(rows, 8, async (a) =>
    assert.equal((await reopened.read(a, true)).size, 12 * 1024),
  );
  console.log('读完全部缩略图 ' + ms(now() - read));
  const first = rows[0];
  assert.equal(await fileId(await reopened.read(first)), first.id);
  console.log('首份原文件一致。包含散列与实际磁盘读写，不含图片解码、浏览器权限或绘制。');
} finally {
  await rm(path, { recursive: true, force: true });
}
