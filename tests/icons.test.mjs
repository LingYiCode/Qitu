// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import * as icons from 'lucide-react';

const paths = [
  'src/main.tsx',
  'src/index.html',
  'src/style.css',
  ...(await readdir('src/ui')).filter((p) => /\.(tsx?|css)$/.test(p)).map((p) => 'src/ui/' + p),
];
const sources = new Map(
  await Promise.all(paths.map(async (path) => [path, await readFile(path, 'utf8')])),
);

test('interface symbols and interactive icons use outlines, without emoji or filled glyphs', () => {
  const used = new Set();
  for (const [path, src] of sources) {
    // Keep the text copyright sign in the license notice.
    assert.doesNotMatch(
      src.replaceAll('©', ''),
      /[\p{Extended_Pictographic}\p{Regional_Indicator}\uFE0F\u20E3]/u,
      path,
    );
    assert.doesNotMatch(src, /\bfill\s*=\s*(?!['"]none['"])/i, path);
    assert.doesNotMatch(src, /\bfill\s*:\s*(?!none\b)\S/i, path);
    for (const [, names] of src.matchAll(/import\s*\{([^}]+)\}\s+from\s+['"]lucide-react['"]/g)) {
      for (const name of names.split(',')) {
        const [component] = name.trim().split(/\s+/);
        if (component && component !== 'type') used.add(component);
      }
    }
  }
  for (const icon of ['Star', 'Heart', 'Play']) assert(used.has(icon));
  // Some Lucide components include a filled inner shape despite an outline root.
  for (const icon of used) {
    const svg = renderToStaticMarkup(createElement(icons[icon]));
    assert.match(svg, /<svg [^>]*fill="none"[^>]*stroke="currentColor"/, icon);
    assert.doesNotMatch(svg, /\bfill="(?!none")/, icon);
  }
});

test('the application mark and favicon share the same stroked paths and geometry', () => {
  const logo = sources.get('src/ui/common.tsx').match(/<svg\b[\s\S]*?<\/svg>/)[0];
  const icon = decodeURIComponent(
    sources.get('src/index.html').match(/href="data:image\/svg\+xml,([^"]+)"/)[1],
  ).replaceAll("'", '"');
  for (const svg of [icon, logo]) {
    assert.match(svg, /fill="none"/);
    assert.match(svg, /stroke="#[\da-f]{6}"/i);
    assert.doesNotMatch(svg, /fill="(?!none")/);
  }
  const geometry = (svg) => svg.match(/\b(?:viewBox|d|cx|cy|r|stroke)="[^"]+"/g);
  assert.deepEqual(geometry(logo), geometry(icon));
});
