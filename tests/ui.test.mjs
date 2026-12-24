// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { build } from 'esbuild';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { Library } from '../src/storage/library.ts';
import { MemoryStore } from '../src/storage/store.ts';
import { incoming } from './fixtures.mjs';

const bundle = await build({
  entryPoints: ['src/ui/Workspace.tsx'],
  bundle: true,
  write: false,
  platform: 'node',
  format: 'cjs',
  packages: 'external',
  define: { __VERSION__: '"test"' },
});
const mod = { exports: {} };
const mount = new Function(
  'module',
  'exports',
  'require',
  'window',
  'localStorage',
  bundle.outputFiles[0].text,
);
const screen = { innerWidth: 1440 };
mount(mod, mod.exports, createRequire(import.meta.url), screen, { getItem: () => null });
function render(lib) {
  return renderToStaticMarkup(createElement(mod.exports.Workspace, { lib }));
}

test('the initial workspace renders offline import controls, library settings, and license access', () => {
  screen.innerWidth = 1440;
  const html = render(new Library(new MemoryStore()));
  assert.match(html, /把灵感拖到这里/);
  assert.match(html, /先逛逛示例库/);
  assert.match(html, /AGPLv3/);
  assert.match(html, /临时保存/);
  assert.match(html, /本地文件夹存储/);
  assert.match(html, /aria-label="搜索素材"/);
  assert.doesNotMatch(html, /src="https?:\/\//);
});

test('library titles and imported tags are escaped and large collections do not render offscreen cards on startup', async () => {
  screen.innerWidth = 1440;
  const lib = new Library(new MemoryStore());
  const folder = await lib.addFolder('<script>unsafe</script>');
  await lib.ingest(
    Array.from({ length: 600 }, (_, i) => incoming(i)),
    folder.id,
    ['<img onerror=alert(1)>'],
  );
  const html = render(lib);
  assert.match(html, /&lt;script&gt;unsafe/);
  assert.match(html, /&lt;img onerror/);
  assert.match(html, /600 项素材/);
  assert.doesNotMatch(html, /<script>/);
  assert.doesNotMatch(html, /把灵感拖到这里/);
  assert((html.match(/role="option"/g) ?? []).length < 60);
  screen.innerWidth = 380;
  const small = render(lib);
  assert.match(small, /打开侧栏/);
  assert.doesNotMatch(small, /<aside class="sidebar"/);
});
