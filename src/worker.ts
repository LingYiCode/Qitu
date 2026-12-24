// SPDX-License-Identifier: AGPL-3.0-only
import { analyzeFrame, fileId } from './core/media.ts';
self.onmessage = async (event: MessageEvent<{ file: File; action: 'hash' | 'image' }>) => {
  const { file, action } = event.data;
  try {
    if (action === 'hash') {
      self.postMessage({ result: await fileId(file) });
      return;
    }
    const bitmap = await createImageBitmap(file);
    try {
      self.postMessage({ result: await analyzeFrame(bitmap, bitmap.width, bitmap.height) });
    } finally {
      bitmap.close();
    }
  } catch (err) {
    self.postMessage({ error: err instanceof Error ? err.message : '处理失败' });
  }
};
