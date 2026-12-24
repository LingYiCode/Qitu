// SPDX-License-Identifier: AGPL-3.0-only
import { build } from 'esbuild';
import { createHash } from 'node:crypto';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { zip } from './zip.mjs';

const shared = {
  bundle: true,
  write: false,
  minify: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  legalComments: 'none',
  charset: 'utf8',
};
const pkg = JSON.parse(await readFile('package.json', 'utf8'));
const worker = await build({ ...shared, entryPoints: ['src/worker.ts'] });
const sorter = await build({ ...shared, entryPoints: ['src/order-worker.ts'] });
const app = await build({
  ...shared,
  entryPoints: ['src/main.tsx'],
  outdir: 'dist',
  define: {
    __ORDER_WORKER__: JSON.stringify(sorter.outputFiles[0].text),
    __WORKER_SOURCE__: JSON.stringify(worker.outputFiles[0].text),
    __VERSION__: JSON.stringify(pkg.version),
    'process.env.NODE_ENV': '"production"',
  },
});
const js = app.outputFiles
  .find((f) => f.path.endsWith('.js'))
  .text.replace(/<\/script/gi, '<\\/script');
const css = app.outputFiles.find((f) => f.path.endsWith('.css')).text;
const hash = createHash('sha256').update(js).digest('base64');
const sourcePaths = [
  'AGENTS.md',
  'Qitu.cmd',
  'README.md',
  'LICENSE',
  'package.json',
  'package-lock.json',
  'tsconfig.json',
  '.prettierrc.json',
  '.editorconfig',
  '.gitattributes',
  '.gitignore',
];
async function include(dir) {
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = dir + '/' + entry.name;
    if (
      entry.isDirectory() &&
      !entry.name.startsWith('.') &&
      !/\.(?:library|qitu)$/i.test(entry.name)
    )
      await include(path);
    else if (entry.isFile() && /\.(?:tsx?|mjs|css|svg|html|md)$/.test(path)) sourcePaths.push(path);
  }
}
for (const dir of ['src', 'scripts', 'tests']) await include(dir);
const source = zip(
  await Promise.all(
    sourcePaths
      .sort()
      .map(async (path) => ({ name: 'Qitu/' + path, contents: await readFile(path) })),
  ),
);
const notices = [];
for (const dep of ['react', 'react-dom', 'scheduler', 'lucide-react']) {
  const root = 'node_modules/' + dep + '/';
  const version = JSON.parse(await readFile(root + 'package.json', 'utf8')).version;
  notices.push(dep + ' ' + version + '\n' + (await readFile(root + 'LICENSE', 'utf8')));
}
const license = await readFile('LICENSE', 'utf8');
const html = (await readFile('src/index.html', 'utf8'))
  .replace('@@HASH@@', hash)
  .replace(/@@STYLE@@;?/, () => css)
  .replace('@@SOURCE@@', source.toString('base64'))
  .replace('@@LICENSE@@', Buffer.from(license + '\n\n' + notices.join('\n\n')).toString('base64'))
  .replace(/<script>\s*@@SCRIPT@@\s*<\/script>/, () => '<script>' + js + '</script>');
const launcher = await readFile('Qitu.cmd');
const portable = zip([
  { name: 'Qitu/Qitu.cmd', contents: launcher },
  { name: 'Qitu/Qitu.html', contents: Buffer.from(html) },
  { name: 'Qitu/LICENSE', contents: Buffer.from(license) },
  { name: 'Qitu/THIRD-PARTY.txt', contents: Buffer.from(notices.join('\n\n')) },
  { name: 'Qitu/Qitu-source.zip', contents: source },
]);
await mkdir('dist', { recursive: true });
await Promise.all([
  writeFile('dist/Qitu.html', html),
  writeFile('dist/Qitu.cmd', launcher),
  writeFile('dist/Qitu-portable.zip', portable),
  writeFile('dist/Qitu-source.zip', source),
  writeFile('dist/LICENSE', license),
  writeFile('dist/THIRD-PARTY.txt', notices.join('\n\n')),
]);
console.log(
  'dist/Qitu.html · ' + Math.round(Buffer.byteLength(html) / 1024) + ' KiB · 含可下载源码与许可',
);
