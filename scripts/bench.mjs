// SPDX-License-Identifier: AGPL-3.0-only
import { performance } from 'node:perf_hooks';
import { cpus } from 'node:os';
import { SearchIndex, summarize } from '../src/core/search.ts';
import { emptyFilters, newCatalog } from '../src/core/model.ts';
import { layout } from '../src/core/layout.ts';
import { sample } from '../tests/fixtures.mjs';

const useRust = process.argv.includes('--rust');
const count = Number(process.argv.slice(2).find((x) => x !== '--rust' && x !== '--cold') || 100000);
const kernel = useRust
  ? new WebAssembly.Module(await (await import('./rust.mjs')).buildRust(true))
  : null;
console.log('视觉检索引擎 · ' + (kernel ? 'Rust / WebAssembly' : 'TypeScript'));
if (!Number.isInteger(count) || count < 1 || count > 1000000)
  throw new Error('素材数量应为 1 至 1000000');
const library = newCatalog();
const names = [
  '山海日落',
  '品牌视觉',
  '城市夜景',
  '极简海报',
  '南方小镇',
  '春日花卉',
  '留白',
  '秋天森林',
  '建筑平面',
  '日出',
];
const tags = ['自然', '风景', '界面', '海报', '壁纸', '旅行', '参考', '摄影'];
for (let i = 0; i < count; i++) {
  const n = (i * 7919) % count;
  const a = sample(i, {
    name: names[n % 10] + ' · ' + n,
    tags: [tags[n % 8], tags[(n + 3) % 8]],
    colors: [
      n % 2 === 0 ? '#5891ee' : '#de9710',
      '#' + ((n * 313) % 16777216).toString(16).padStart(6, '0'),
    ],
    ext: ['jpg', 'png', 'webp'][n % 3],
    rating: n % 6,
    width: 800 + (n % 2500),
    height: 600 + (n % 1900),
    note: n % 11 === 0 ? '版式参考' : '',
    favorite: n % 9 === 1,
  });
  a.fingerprint = a.id.slice(0, 16);
  library.assets.set(a.id, a);
}
function timed(fn) {
  const start = performance.now(),
    result = fn();
  return { ms: performance.now() - start, result };
}
function measure(label, fn, n = 40) {
  for (let i = 0; i < 4; i++) fn(i);
  const times = [];
  let total = 0;
  for (let i = 0; i < n; i++) {
    const run = timed(() => fn(i));
    times.push(run.ms);
    total += run.result;
  }
  times.sort((a, b) => a - b);
  console.log(
    label +
      '    p50 ' +
      times[Math.ceil(n * 0.5) - 1].toFixed(2) +
      ' ms    p95 ' +
      times[Math.ceil(n * 0.95) - 1].toFixed(2) +
      ' ms    平均结果 ' +
      (total / n).toFixed(0),
  );
}
console.log(
  'Node ' +
    process.versions.node +
    ' | ' +
    cpus()[0].model +
    ' | ' +
    count.toLocaleString() +
    ' 条合成素材记录',
);
const init = timed(() => new SearchIndex(library.assets.values(), kernel));
const search = init.result;
const first = timed(() => search.query(emptyFilters, library));
console.log(
  '建立索引 ' + init.ms.toFixed(2) + ' ms    首次排序查询 ' + first.ms.toFixed(2) + ' ms',
);
if (!process.argv.includes('--cold') && search.canWarm) {
  const samples = [];
  let done = false;
  while (!done) {
    const slice = timed(() => search.warm());
    done = slice.result;
    samples.push(slice.ms);
  }
  samples.sort((a, b) => a - b);
  console.log(
    '模拟空闲预热 ' +
      samples.length +
      ' 片 · 累计 ' +
      samples.reduce((a, b) => a + b, 0).toFixed(2) +
      ' ms · 单片 p95 ' +
      samples[Math.ceil(0.95 * samples.length) - 1].toFixed(2) +
      ' ms · 最大 ' +
      samples.at(-1).toFixed(2) +
      ' ms',
  );
} else console.log('跳过空闲预热');
measure(
  '关键词检索',
  (i) => search.query({ ...emptyFilters, text: names[i % 10].slice(0, 2) }, library).length,
);
measure(
  '多条件检索',
  (i) =>
    search.query(
      { ...emptyFilters, text: '-日出', tags: [tags[i % 8]], rating: 3, minWidth: 1200 },
      library,
    ).length,
);
measure(
  '连续输入完整关键词',
  (i) => {
    let total = 0;
    const value = names[i % names.length];
    for (let len = 1; len <= value.length; len++)
      total += search.query({ ...emptyFilters, text: value.slice(0, len) }, library).length;
    return total;
  },
  20,
);
measure(
  '单标签检索',
  (i) => search.query({ ...emptyFilters, tags: [tags[i % tags.length]] }, library).length,
);
console.log(
  '首次色彩检索 ' +
    timed(() => search.query({ ...emptyFilters, color: '#5792ed' }, library)).ms.toFixed(2) +
    ' ms',
);
measure(
  '色彩检索',
  (i) =>
    search.query({ ...emptyFilters, color: i % 2 ? '#5792ed' : '#de9811', tolerance: 12 }, library)
      .length,
);
console.log(
  '首次相似图检索 ' +
    timed(() => search.query({ ...emptyFilters, similar: first.result[0].id }, library)).ms.toFixed(
      2,
    ) +
    ' ms',
);
measure(
  '相似图检索',
  (i) => search.query({ ...emptyFilters, similar: first.result[i % count].id }, library).length,
  24,
);
const byName = { key: 'name', desc: false };
const named = timed(() => search.query(emptyFilters, library, byName));
console.log('首次名称排序 ' + named.ms.toFixed(2) + ' ms（浏览器大库在后台线程执行）');
measure('名称排序后修改收藏', (i) => {
  const old = library.assets.get(named.result[(i * 3507) % count].id);
  const updated = { ...old, favorite: !old.favorite, modified: Date.now() };
  library.assets.set(old.id, updated);
  search.update([updated]);
  return search.query(emptyFilters, library, byName).length;
});
measure('侧栏统计', () => summarize(library).total, 10);
for (const mode of ['grid', 'masonry', 'justified', 'list']) {
  const { ms, result: grid } = timed(() => layout(first.result, 1336, 210, mode, true));
  console.log(mode + ' 布局 ' + ms.toFixed(2) + ' ms');
  measure(mode + ' 可见区计算', (i) => grid.visible((i * grid.height) / 1000, 864).length, 1000);
}
console.log('仅测内存查询和几何计算，不含文件读写、图片解码或浏览器绘制。');
