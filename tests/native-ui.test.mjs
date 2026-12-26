// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { lineIcons, nativeUI, syncUI, themeColors, uiPath } from '../scripts/native-ui.mjs';

test('Cargo can use the committed desktop resources without a JavaScript runtime', async () => {
  await syncUI({ check: true });
  const code = await readFile(uiPath, 'utf8');
  assert.equal(code, await nativeUI());
  assert.match(code, /Option<&'static \[u8\]>/);
  assert.doesNotMatch(code, /(?:<html|<script|<style|createRoot|ReactDOM|javascript:)/i);
});

test('desktop icons are self-contained SVG paths on the same grid', async () => {
  const icons = new Map(await lineIcons());
  const required = `grid heart picture close help folder smaller larger refresh previous next fit lock
    library recent archive tag find trash folder-line quick smart sort asc desc down up switch check
    done star rated keyboard sun moon search left-panel right-panel masonry list justified filter
    bars download undo edit more copy info palette menu settings import compare link library-case
    folder-open folder-plus chevron-right chevron-down funnel landscape portrait square wide`;
  for (const name of required.split(/\s+/)) assert(icons.has(name), name);
  for (const [name, svg] of icons) {
    assert.match(svg, /^<svg [^>]*width="24" height="24" viewBox="0 0 24 24">/);
    assert.match(svg, /<path d="M[mzlhvcsqta0-9 .,-]+" stroke="black"/i);
    assert.match(svg, /stroke-linecap="round" stroke-linejoin="round" fill="none"/);
    assert(svg.includes(`stroke-width="${name === 'rated' ? 2.6 : 1.75}"`));
    assert.doesNotMatch(svg, /<(?!\/?(?:svg|path)\b)|\b(?:href|on\w+|style)=|url\(/i);
  }
});

test('layout icons show four rounded cells with distinct row and column arrangements', async () => {
  const icons = new Map(await lineIcons());
  function cells(name) {
    const path = icons.get(name).match(/<path d="([^"]+)"/)[1];
    const shapes = path.split('Z').filter(Boolean);
    assert.equal(shapes.length, 4, name);
    return shapes.map((shape) => {
      // Each quadratic corner's control point is the corner before rounding.
      const corners = [...shape.matchAll(/Q([\d.]+) ([\d.]+)/g)];
      assert.equal(corners.length, 4, name);
      const xs = corners.map((corner) => Number(corner[1]));
      const ys = corners.map((corner) => Number(corner[2]));
      const x = Math.min(...xs);
      const y = Math.min(...ys);
      return { x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y };
    });
  }

  const grid = cells('grid');
  const columns = cells('masonry');
  const rows = cells('justified');
  assert(grid.every(({ w, h }) => w === h && w === grid[0].w));
  assert(columns.every(({ w }) => w === grid[0].w));
  assert(rows.every(({ h }) => h === grid[0].h));
  assert.equal(new Set(columns.map(({ h }) => h)).size, 2);
  assert.equal(new Set(rows.map(({ w }) => w)).size, 2);
  assert.equal(new Set(columns.map(({ y }) => y)).size, 3);
  assert.equal(new Set(rows.map(({ x }) => x)).size, 3);
  for (const layout of [grid, columns, rows]) {
    for (const [i, a] of layout.entries()) {
      for (const b of layout.slice(i + 1)) {
        const gap = Math.max(b.x - a.x - a.w, a.x - b.x - b.w, b.y - a.y - a.h, a.y - b.y - b.h);
        assert(((gap - 1.75) * 14) / 24 >= 1, 'one visible pixel between cells at 14 px');
      }
    }
  }
});

test('pane controls mirror the divider and transfer arrows point in opposite directions', async () => {
  const icons = new Map(await lineIcons());
  const path = (name) => icons.get(name).match(/<path d="([^"]+)"/)[1];
  const [left, right] = ['left-panel', 'right-panel'].map((name) => path(name).split('ZM'));
  assert.equal(left[0], right[0]);
  const [x, y, height] = left[1].split(/[ v]/).map(Number);
  assert(x < 12 && height > 0);
  assert.deepEqual(right[1].split(/[ v]/).map(Number), [24 - x, y, height]);
  for (const [name, sign] of [
    ['import', 1],
    ['download', -1],
  ]) {
    const [, start, tip, wing] = path(name).match(/M12 ([\d.]+)V([\d.]+)M[\d.]+ ([\d.]+)/);
    assert.equal(Math.sign(tip - start), sign, name);
    assert.equal(Math.sign(tip - wing), sign, name);
  }
});

test('workspace labels retain contrast across panel backgrounds and selections', async () => {
  const css = await readFile('src/ui/theme.css', 'utf8');
  const colors = new Map(
    [...css.matchAll(/--([a-z-]+): #([a-f\d]+);/gi)].map(([, k, v]) => [k, v]),
  );
  function luminance(hex) {
    const channels = hex.match(/../g).map((value) => parseInt(value, 16) / 255);
    const [r, g, b] = channels.map((v) =>
      v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4,
    );
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }
  function contrast(a, b) {
    const [l, h] = [a, b].map(luminance).sort((x, y) => x - y);
    return (h + 0.05) / (l + 0.05);
  }
  for (const mode of ['dark', 'light']) {
    const color = (key) => colors.get(`${mode}-${key}`);
    for (const surface of ['bg', 'bar', 'soft', 'hover', 'active']) {
      for (const ink of ['ink', 'muted', 'accent']) {
        assert(contrast(color(ink), color(surface)) >= 4.5, `${mode} ${ink} on ${surface}`);
      }
    }
    assert(contrast('ffffff', color('primary')) >= 4.5, `${mode} white on primary`);
  }
});

test('CSS input maps light, dark and viewer colors to typed Rust values', async () => {
  const css = await readFile('src/ui/theme.css', 'utf8');
  const sample = css
    .replace(/--dark-bg:[^;]+;/, '--dark-bg: #aBcDef;')
    .replace(/--light-bg:[^;]+;/, '--light-bg: #012345;')
    .replace(/--viewer-accent:[^;]+;/, '--viewer-accent: #2468AC;');
  const output = themeColors(sample);
  assert.equal(themeColors(sample.replaceAll('\n', '\r\n')), output);
  assert.match(output, /pub const ACCENT: u32 = 0x2468ac;/);
  assert.match(output, /if dark .*?bg: 0xabcdef,.*?else .*?bg: 0x012345,/s);
  assert.throws(() => themeColors(sample.replace('#aBcDef', 'red')), /无效/);
  assert.throws(() => themeColors(css.replace('--dark-bg', '--light-bg')), /重复/);
  assert.throws(() => themeColors(css.replace('--dark-bg', '--dark-back')), /缺少/);
  assert.throws(() => themeColors(css.replace('}', '--viewer-extra: #111111; }')), /未使用/);
  assert.throws(() => themeColors(css + '.card { color: red }'), /:root/);
});
