// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import {
  checkExecutable,
  nativeArchive,
  viewerNotices,
  viewerOptions,
} from '../scripts/build-viewer.mjs';
import { demoArt, demoPath } from '../scripts/demo-art.mjs';
import { zip } from '../scripts/zip.mjs';
import { sources } from '../scripts/sources.mjs';

const gnu = 'x86_64-pc-windows-gnu';

test('viewer builds and license metadata use the same locked target and offline policy', () => {
  const native = viewerOptions([]);
  assert.match(native.target, /-pc-windows-msvc$/);
  assert.equal(native.binary, 'QituView');
  assert(!native.build.includes('--offline'));
  const { build, metadata } = viewerOptions(['--target', gnu, '--offline']);
  for (const command of [build, metadata]) {
    assert(command.includes('--locked') && command.includes('--offline'));
    assert(command.includes('viewer/Cargo.toml'));
  }
  assert(build.includes('--release'));
  assert.equal(build[build.indexOf('--target') + 1], gnu);
  assert.equal(metadata[metadata.indexOf('--filter-platform') + 1], gnu);
  assert.throws(() => viewerOptions(['--target', '../target']));
  assert.throws(() => viewerOptions(['--unlocked']));
});

test('native desktop targets a GUI executable and packages the matching source without a launcher', () => {
  const { build, binary } = viewerOptions(['--desktop', '--target', gnu, '--offline']);
  assert.equal(binary, 'Qitu');
  assert.equal(build[build.indexOf('--bin') + 1], binary);
  assert(build.includes('--locked') && build.includes('--release') && build.includes('--offline'));
  const exe = Buffer.alloc(256);
  exe.write('MZ');
  exe.writeUInt32LE(80, 60);
  exe.write('PE', 80);
  exe.writeUInt16LE(0x8664, 84);
  exe.writeUInt16LE(0x20b, 104);
  exe.writeUInt16LE(3, 172);
  assert.throws(() => checkExecutable(exe, gnu));
  exe.writeUInt16LE(2, 172);
  checkExecutable(exe, gnu);
  assert.throws(() => checkExecutable(exe, 'aarch64-pc-windows-msvc'));
  assert.throws(() => checkExecutable(exe.subarray(0, 120), gnu));
  const [readme, license, notices, source] = ['readme', 'license', 'notices', 'source'].map((x) =>
    Buffer.from(x),
  );
  assert.deepEqual(
    nativeArchive(binary, { exe, readme, license, notices, source }),
    zip([
      { name: 'Qitu/Qitu.exe', contents: exe },
      { name: 'Qitu/README.md', contents: readme },
      { name: 'Qitu/LICENSE', contents: license },
      { name: 'Qitu/Qitu-THIRD-PARTY.txt', contents: notices },
      { name: 'Qitu/Qitu-source.zip', contents: source },
    ]),
  );
});

test('native samples are generated from the original local SVGs', async () => {
  const data = await readFile(demoPath, 'utf8');
  assert.equal(data, demoArt(), 'Regenerate with node scripts/demo-art.mjs');
  const drawings = JSON.parse(data);
  assert.equal(drawings.length, 16);
  assert.equal(drawings[0].title, '薄暮山谷');
  for (const { svg } of drawings) {
    assert.match(svg, /^<svg /);
    assert.doesNotMatch(svg, /<(?:image|script|foreignObject)|href\s*=|url\((?!#)/i);
  }
});

test('viewer notices cover resolved packages, preserve texts and omit machine paths', async (t) => {
  const dir = await mkdtemp(join(tmpdir(), 'qitu-private-path-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const empty = join(dir, 'empty');
  await mkdir(empty);
  await writeFile(join(dir, 'LICENSE-MIT'), 'Example license body');
  await writeFile(join(dir, 'THIRD_PARTY_NOTICES.md'), 'Nested notice');
  const crate = (name, version, license, path = empty) => ({
    name,
    version,
    id: name + '@' + version,
    license,
    manifest_path: join(path, 'Cargo.toml'),
  });
  const packages = [
    crate('qitu-view', '0.2.0', 'AGPL-3.0-only'),
    crate('ignored', '1.0.0', 'MIT'),
    crate('qitu-visual', '0.2.0', 'AGPL-3.0-only', 'rust'),
    crate('example', '1.0.0', 'MIT', dir),
    crate('example', '2.0.0', 'MIT', dir),
    crate('taffy', '0.16.1', 'MIT'),
    { ...crate('seahash', '4.1.0', 'MIT'), authors: ['Example contributor'] },
    crate('dual', '0.1.0', 'MIT/Apache-2.0'),
  ];
  const root = packages[0].id;
  const nodes = packages.filter((pkg) => pkg.name !== 'ignored').map(({ id }) => ({ id }));
  const graph = { packages, resolve: { root, nodes } };
  const notices = await viewerNotices(graph, gnu);
  assert.doesNotMatch(notices, /qitu-private-path|ignored|qitu-view|qitu-visual/);
  for (const pkg of packages.slice(3)) assert(notices.includes(pkg.name + ' ' + pkg.version));
  assert.match(notices, /Example contributor/);
  for (const text of ['Example license body', 'Nested notice'])
    assert.equal(notices.split(text).length, 2);
  const files = (await sources()).filter(
    (p) => p.startsWith('viewer/licenses/') && p.endsWith('.txt'),
  );
  for (const path of ['rust/RUNTIME-LICENSE', ...files]) {
    assert(notices.includes((await readFile(path, 'utf8')).trim()), path);
  }
  const native = await viewerNotices(graph, 'x86_64-pc-windows-msvc');
  assert.doesNotMatch(native, /MinGW-w64|GCC RUNTIME LIBRARY EXCEPTION/);
  nodes.push({ id: packages[1].id });
  await assert.rejects(viewerNotices(graph, gnu), /缺少许可正文 ignored 1\.0\.0/);
});

test('corresponding source includes the viewer but excludes runtime data and tools', async () => {
  const files = await sources();
  for (const file of [
    'scripts/build-viewer.mjs',
    'scripts/demo-art.mjs',
    'rust/Cargo.toml',
    'rust/src/lib.rs',
    'rust/src/scan.rs',
    'viewer/desktop.md',
    'viewer/src/manager.rs',
    'viewer/src/manager/art.rs',
    demoPath,
    'viewer/README.md',
    'viewer/Cargo.toml',
    'viewer/Cargo.lock',
    'viewer/build.rs',
    'viewer/src/logo.svg',
    'viewer/src/QituView.ico',
    'viewer/src/QituView.rc',
    'viewer/src/main.rs',
    'viewer/src/lib.rs',
    'viewer/src/library.rs',
  ])
    assert(files.includes(file), file);
  for (const path of files.filter((file) => file.startsWith('viewer/'))) {
    assert.match(
      path,
      /^viewer\/(?:Cargo\.(?:toml|lock)|(?:README|desktop)\.md|build\.rs|src\/(?:manager\/art\.json|logo\.svg|QituView\.(?:ico|rc))|licenses\/[^/]+\.(?:md|txt)|(?:src|tests)\/.+\.rs)$/,
    );
    assert.doesNotMatch(path, /\.qitu|\.library|\/target\//);
  }
});
