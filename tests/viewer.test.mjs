// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { viewerNotices, viewerOptions } from '../scripts/build-viewer.mjs';
import { sources } from '../scripts/sources.mjs';

const gnu = 'x86_64-pc-windows-gnu';

test('viewer builds and license metadata use the same locked target and offline policy', () => {
  const native = viewerOptions([]);
  assert.match(native.target, /-pc-windows-msvc$/);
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
  assert.doesNotMatch(notices, /qitu-private-path|ignored|qitu-view/);
  for (const pkg of packages.slice(2)) assert(notices.includes(pkg.name + ' ' + pkg.version));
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
      /^viewer\/(?:Cargo\.(?:toml|lock)|README\.md|build\.rs|src\/(?:logo\.svg|QituView\.(?:ico|rc))|licenses\/[^/]+\.(?:md|txt)|(?:src|tests)\/.+\.rs)$/,
    );
    assert.doesNotMatch(path, /\.qitu|\.library|\/target\//);
  }
});
