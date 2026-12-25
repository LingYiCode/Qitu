// SPDX-License-Identifier: AGPL-3.0-only
import { toLab } from './color.ts';
import { isVideo, type Asset } from './model.ts';
import { word, popcount, visualModule } from './visual.ts';

export type Sensitivity = 'strict' | 'balanced' | 'loose';
export const thresholds = {
  strict: [0, 2, 0.005],
  balanced: [2, 6, 0.015],
  loose: [3, 12, 0.04],
} as const;
export type ScanRequest = {
  data: ArrayBuffer;
  sensitivity: Sensitivity;
  module: WebAssembly.Module | null;
};
export type ScanReply =
  | { progress: number }
  | { roots: Uint32Array<ArrayBuffer> }
  | { error: string };
type Progress = (ratio: number) => void;

const stride = 40;
const pause = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

// Match rust/src/scan.rs exactly. Only fingerprint, first swatch and aspect
// leave this thread. Neither paths nor original image data are transferred.
export async function packImages(
  input: readonly Asset[],
  signal: AbortSignal,
  progress?: Progress,
) {
  signal.throwIfAborted();
  const assets: Asset[] = [];
  const data = new ArrayBuffer(input.length * stride);
  const words = new Uint32Array(data);
  const numbers = new Float64Array(data);
  let start = performance.now();
  for (let i = 0; i < input.length; i++) {
    if (i % 512 === 0 && performance.now() - start >= 5) {
      progress?.(i / input.length);
      await pause();
      signal.throwIfAborted();
      start = performance.now();
    }
    const item = input[i];
    if (item.removed || isVideo(item.ext) || !item.colors.length) continue;
    const n = assets.length;
    const [l, a, b] = toLab(item.colors[0]);
    words[n * 10] = word(item.fingerprint, 8);
    words[n * 10 + 1] = word(item.fingerprint, 0);
    numbers[n * 5 + 1] = l;
    numbers[n * 5 + 2] = a;
    numbers[n * 5 + 3] = b;
    numbers[n * 5 + 4] = item.width / item.height;
    assets.push(item);
  }
  progress?.(1);
  signal.throwIfAborted();
  return {
    assets,
    data: assets.length === input.length ? data : data.slice(0, assets.length * stride),
  };
}

type ScanKernel = {
  memory: WebAssembly.Memory;
  allocate_scan: (n: number) => number;
  scan_groups: (bits: number, color: number, aspect: number, end: number) => number;
};

// Index only the first member of each group. Each bit belongs to one of
// four bands, so a candidate with <= 3 changed bits must hit a band.
async function portableScan(
  { data, sensitivity }: ScanRequest,
  signal?: AbortSignal,
  progress?: Progress,
) {
  const [bits, color, aspect] = thresholds[sensitivity];
  const count = data.byteLength / stride;
  const words = new Uint32Array(data);
  const nums = new Float64Array(data);
  const heads = new Int32Array(4 * 65536).fill(-1);
  const counts = new Uint32Array(heads.length);
  const bins = new Uint32Array(4);
  // The 3 x 3 neighborhood includes all possible matches across cell edges.
  const offsets = [0, 1, -1, 53, -53, 52, -52, 54, -54];
  function key(i: number, b: number) {
    return (
      b * 65536 +
      ((words[i * 10] >>> (8 * b)) & 255) +
      (((words[i * 10 + 1] >>> (8 * b)) & 255) << 8)
    );
  }
  for (let i = 0; i < count; i++) for (let b = 0; b < 4; b++) counts[key(i, b)]++;
  const links = new Int32Array(count * 4);
  const seen = new Uint32Array(count);
  const roots = new Uint32Array(count);
  let start = performance.now();
  for (let i = 0; i < count; i++) {
    if (i % 128 === 0 && performance.now() - start >= 5) {
      progress?.(i / count);
      if (signal) {
        await pause();
        signal.throwIfAborted();
      }
      start = performance.now();
    }
    const lo = words[i * 10],
      hi = words[i * 10 + 1],
      ratio = nums[i * 5 + 4];
    let root = i,
      best = Infinity,
      cell: number | undefined;
    for (let b = 0; b < 4; b++) {
      const raw = key(i, b),
        dense = counts[raw] >= 64;
      if (dense)
        cell ??=
          Math.floor(nums[i * 5 + 1] / (1.1 * color)) +
          Math.floor(Math.log(ratio) / (1.1 * aspect)) * 53;
      bins[b] = b * 65536 + ((raw + (dense ? cell! : 0)) & 65535);
      for (let p = 0; p < (dense ? 9 : 1); p++) {
        const head = b * 65536 + ((bins[b] + offsets[p]) & 65535);
        for (let j = heads[head]; j !== -1; j = links[j * 4 + b]) {
          if (seen[j] === i) continue;
          seen[j] = i;
          const weight = popcount(lo ^ words[j * 10]) + popcount(hi ^ words[j * 10 + 1]);
          const other = nums[j * 5 + 4];
          if (weight > bits || Math.abs(ratio - other) > aspect * Math.max(ratio, other)) continue;
          const dl = nums[i * 5 + 1] - nums[j * 5 + 1],
            da = nums[i * 5 + 2] - nums[j * 5 + 2],
            db = nums[i * 5 + 3] - nums[j * 5 + 3];
          const distance = Math.sqrt(dl * dl + da * da + db * db);
          const score = weight + 0.4 * distance;
          if (distance <= color && (score < best || (score === best && j < root))) {
            best = score;
            root = j;
          }
        }
      }
    }
    if (root === i)
      for (let b = 0; b < 4; b++) {
        links[i * 4 + b] = heads[bins[b]];
        heads[bins[b]] = i;
      }
    roots[i] = root;
  }
  return roots;
}

export async function scanPacked(request: ScanRequest, signal?: AbortSignal, progress?: Progress) {
  const { module, data, sensitivity } = request;
  signal?.throwIfAborted();
  if (!Object.hasOwn(thresholds, sensitivity) || data.byteLength % stride)
    throw new Error('相似图片扫描参数无效');
  if (!module) return portableScan(request, signal, progress);
  const kernel = new WebAssembly.Instance(module).exports as unknown as ScanKernel;
  const n = data.byteLength / stride;
  const ptr = kernel.allocate_scan(n);
  new Uint8Array(kernel.memory.buffer, ptr, data.byteLength).set(new Uint8Array(data));
  const [bits, color, aspect] = thresholds[sensitivity];
  let addr = 0,
    start = performance.now();
  for (let i = 0; i < n; i += 1024) {
    const end = Math.min(n, i + 1024);
    addr = kernel.scan_groups(bits, color, aspect, end);
    if (performance.now() - start >= 5) {
      progress?.(end / n);
      if (signal) {
        await pause();
        signal.throwIfAborted();
      }
      start = performance.now();
    }
  }
  // Wasm may grow memory during this call. Transfer a fresh, standalone copy.
  return new Uint32Array(kernel.memory.buffer, addr, n).slice();
}

async function scanInWorker(request: ScanRequest, signal: AbortSignal, progress: Progress) {
  signal.throwIfAborted();
  if (typeof Worker === 'undefined' || typeof __SCAN_WORKER__ === 'undefined')
    return scanPacked(request, signal, progress);
  let worker: Worker;
  const url = URL.createObjectURL(new Blob([__SCAN_WORKER__], { type: 'text/javascript' }));
  try {
    worker = new Worker(url);
  } catch {
    return scanPacked(request, signal, progress);
  } finally {
    URL.revokeObjectURL(url);
  }
  let abort: () => void = () => {};
  try {
    return await new Promise<Uint32Array>((resolve, reject) => {
      abort = () => reject(signal.reason);
      signal.addEventListener('abort', abort, { once: true });
      worker.onerror = () => reject(new Error('相似图片扫描失败'));
      worker.onmessageerror = () => reject(new Error('无法读取扫描结果'));
      worker.onmessage = ({ data }: MessageEvent<ScanReply>) => {
        if ('roots' in data) resolve(data.roots);
        else if ('error' in data) reject(new Error(data.error));
        else progress(data.progress);
      };
      worker.postMessage(request, [request.data]);
    });
  } finally {
    signal.removeEventListener('abort', abort);
    worker.terminate();
  }
}

export async function scanImages(
  input: readonly Asset[],
  sensitivity: Sensitivity,
  signal: AbortSignal,
  onProgress?: Progress,
): Promise<Asset[][]> {
  signal.throwIfAborted();
  onProgress?.(0);
  const { assets, data } = await packImages(input, signal, (n) => onProgress?.(n * 0.35));
  if (assets.length < 2) {
    onProgress?.(1);
    return [];
  }
  const roots = await scanInWorker({ data, sensitivity, module: visualModule() }, signal, (n) =>
    onProgress?.(0.35 + n * 0.55),
  );
  signal.throwIfAborted();
  if (roots.length !== assets.length) throw new Error('相似图片扫描结果不完整');
  const groups = new Map<number, Asset[]>();
  let start = performance.now();
  for (let i = 0; i < roots.length; i++) {
    if (i % 2048 === 0 && performance.now() - start >= 5) {
      onProgress?.(0.9 + (0.1 * i) / roots.length);
      await pause();
      signal.throwIfAborted();
      start = performance.now();
    }
    const root = roots[i];
    if (root === i) continue;
    if (root > i || roots[root] !== root) throw new Error('相似图片扫描结果无效');
    const group = groups.get(root);
    if (group) group.push(assets[i]);
    else groups.set(root, [assets[root], assets[i]]);
  }
  onProgress?.(1);
  return Array.from(groups.values());
}
