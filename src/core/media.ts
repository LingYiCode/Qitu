// SPDX-License-Identifier: AGPL-3.0-only
import { differenceHash, palette } from './color.ts';
export type Analysis = {
  width: number;
  height: number;
  duration: number;
  thumbnail: Blob;
  colors: string[];
  fingerprint: string;
};

export async function fileId(file: Blob) {
  const hash = await crypto.subtle.digest('SHA-256', await file.arrayBuffer());
  return Array.from(new Uint8Array(hash), (byte) => byte.toString(16).padStart(2, '0')).join('');
}

export async function analyzeFrame(
  source: CanvasImageSource,
  width: number,
  height: number,
  duration = 0,
): Promise<Analysis> {
  if (!width || !height) throw new Error('无法获取画面尺寸');
  const scale = Math.min(1, 512 / Math.max(width, height));
  const preview = new OffscreenCanvas(
    Math.max(1, Math.round(width * scale)),
    Math.max(1, Math.round(height * scale)),
  );
  const context = preview.getContext('2d')!;
  context.imageSmoothingQuality = 'high';
  context.drawImage(source, 0, 0, preview.width, preview.height);
  const sample = new OffscreenCanvas(48, 48);
  const ctx = sample.getContext('2d', { willReadFrequently: true })!;
  ctx.drawImage(preview, 0, 0, 48, 48);
  const colors = palette(ctx.getImageData(0, 0, 48, 48).data);
  ctx.clearRect(0, 0, 48, 48);
  ctx.drawImage(preview, 0, 0, 9, 8);
  const fingerprint = differenceHash(ctx.getImageData(0, 0, 9, 8).data);
  const thumbnail = await preview.convertToBlob({ type: 'image/webp', quality: 0.83 });
  return { width, height, duration, thumbnail, colors, fingerprint };
}
