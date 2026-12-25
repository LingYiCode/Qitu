// SPDX-License-Identifier: AGPL-3.0-only
import { scanPacked, type ScanRequest } from './core/scan.ts';

self.onmessage = async ({ data }: MessageEvent<ScanRequest>) => {
  try {
    const roots = await scanPacked(data, undefined, (progress) => self.postMessage({ progress }));
    self.postMessage({ roots }, { transfer: [roots.buffer] });
  } catch (err) {
    self.postMessage({ error: err instanceof Error ? err.message : '相似图片扫描失败' });
  }
};
