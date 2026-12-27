// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { crc32, inflateRawSync } from 'node:zlib';
import {
  checkExecutable,
  nativeArchive,
  remapPaths,
  sourceArchive,
  viewerNotices,
  viewerOptions,
} from '../scripts/build-viewer.mjs';
import { demoArt, demoPath } from '../scripts/demo-art.mjs';
import { zip } from '../scripts/zip.mjs';
import { sources } from '../scripts/sources.mjs';

const gnu = 'x86_64-pc-windows-gnu';

test('only MSVC release builds and their tests link the CRT statically', () => {
  const crt = '-Ctarget-feature=+crt-static';
  for (const target of [
    gnu,
    'x86_64-unknown-linux-gnu',
    'x86_64-pc-windows-msvc',
    'aarch64-pc-windows-msvc',
  ]) {
    const flag = remapPaths(target, 'target with spaces');
    const flags = JSON.parse(flag.slice(flag.indexOf('=') + 1));
    assert.equal(flags.includes(crt), target.endsWith('msvc'), target);
    assert(flags.includes('--remap-path-prefix=target with spaces=target'));
  }
});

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
      { name: 'Qitu/Qitu.portable', contents: Buffer.from('Qitu portable v1\n', 'ascii') },
      { name: 'Qitu/README.md', contents: readme },
      { name: 'Qitu/LICENSE', contents: license },
      { name: 'Qitu/Qitu-THIRD-PARTY.txt', contents: notices },
      { name: 'Qitu/Qitu-source.zip', contents: source },
    ]),
  );
});

test('read-only QituView archives keep their original file list without a portable marker', () => {
  const files = Object.fromEntries(
    ['exe', 'readme', 'license', 'notices', 'source'].map((name) => [name, Buffer.from(name)]),
  );
  assert.deepEqual(
    nativeArchive('QituView', files),
    zip([
      { name: 'QituView/QituView.exe', contents: files.exe },
      { name: 'QituView/README.md', contents: files.readme },
      { name: 'QituView/LICENSE', contents: files.license },
      { name: 'QituView/QituView-THIRD-PARTY.txt', contents: files.notices },
      { name: 'QituView/Qitu-source.zip', contents: files.source },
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
    crate('harfrust', '0.5.2', 'MIT'),
    crate('zed-xim-ctext', '0.3.0', 'MIT'),
    crate('zed-xim-parser', '0.3.0', 'MIT'),
    { ...crate('objc2', '0.6.5', 'MIT'), repository: 'https://github.com/madsmtm/objc2' },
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
  for (const target of ['x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu']) {
    const native = await viewerNotices(graph, target);
    assert.doesNotMatch(native, /MinGW-w64|GCC RUNTIME LIBRARY EXCEPTION/);
  }
  nodes.push({ id: packages[1].id });
  await assert.rejects(viewerNotices(graph, gnu), /缺少许可正文 ignored 1\.0\.0/);
});

test('Linux notices retain nested data licenses, XML credits and versioned dependency sources', async (t) => {
  const dir = await mkdtemp(join(tmpdir(), 'qitu-notices-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const protocols = join(dir, 'protocols');
  await mkdir(protocols);
  await writeFile(join(dir, 'LICENSE'), 'Binding license');
  await writeFile(join(protocols, 'COPYING'), 'Protocol license');
  await writeFile(
    join(protocols, 'example.xml'),
    '<protocol><copyright><![CDATA[Protocol author]]></copyright><!-- unrelated --></protocol>',
  );
  await writeFile(join(protocols, 'xcb.xml'), '<!-- Copyright XCB author --><xcb/>');
  const packages = ['wayland-protocols', 'option-ext'].map((name) => ({
    name,
    id: name,
    version: '0.2.0',
    source: 'registry+https://github.com/rust-lang/crates.io-index',
    manifest_path: join(dir, 'Cargo.toml'),
    license: name === 'option-ext' ? 'MPL-2.0' : 'MIT',
  }));
  const resolve = { root: 'Qitu', nodes: packages.map(({ id }) => ({ id })) };
  const notices = await viewerNotices({ packages, resolve }, 'x86_64-unknown-linux-gnu', 'Qitu');
  for (const text of [
    'Protocol license',
    'Protocol author',
    'Copyright XCB author',
    'protocols/example.xml',
    'https://crates.io/api/v1/crates/option-ext/0.2.0/download',
  ])
    assert(notices.includes(text), text);
  assert.doesNotMatch(notices, /unrelated|CDATA|qitu-notices-|MinGW/);
});

test('corresponding source includes the viewer but excludes runtime data and tools', async () => {
  const files = await sources();
  assert.deepEqual(
    files.filter((file) => file.startsWith('docs/') && !file.endsWith('.md')),
    ['docs/menu.png', 'docs/workspace.png'],
  );
  for (const file of [
    '.github/workflows/desktop.yml',
    'scripts/build-viewer.mjs',
    'scripts/demo-art.mjs',
    'scripts/native-ui.mjs',
    'scripts/start.mjs',
    'src/art.ts',
    'src/ui/Icons.tsx',
    'src/ui/theme.css',
    'viewer/src/ui.generated.rs',
    'rust/Cargo.toml',
    'rust/src/lib.rs',
    'rust/src/scan.rs',
    'viewer/desktop.md',
    'viewer/src/manager.rs',
    'viewer/src/manager/art.rs',
    'viewer/src/manager/menus/main.rs',
    'viewer/src/manager/menus/main/catalog.rs',
    'viewer/src/manager/menus/main/model.rs',
    'viewer/src/manager/menus/main/view.rs',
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

test('npm builds the GUI manager by default and keeps tools out of runtime dependencies', async () => {
  const pkg = JSON.parse(await readFile('package.json', 'utf8'));
  assert.equal(pkg.scripts.build, pkg.scripts['build:desktop']);
  for (const [command, expected] of [
    ['build', 'Qitu'],
    ['build:viewer', 'QituView'],
  ]) {
    const [node, script, ...args] = pkg.scripts[command].split(' ');
    assert.equal(node, 'node');
    assert.equal(script, 'scripts/build-viewer.mjs');
    assert.equal(viewerOptions(args).binary, expected);
  }
  assert.deepEqual(pkg.dependencies ?? {}, {});
  const lock = JSON.parse(await readFile('package-lock.json', 'utf8'));
  assert.deepEqual(lock.packages[''].devDependencies, pkg.devDependencies);
  for (const [path, entry] of Object.entries(lock.packages)) {
    if (path) assert.equal(entry.dev, true, path);
  }
});

test('the desktop source archive round-trips every input with valid checksums', async () => {
  const archive = await sourceArchive();
  const end = archive.length - 22;
  assert.equal(archive.readUInt32LE(end), 0x06054b50);
  const files = await sources();
  assert.equal(archive.readUInt16LE(end + 10), files.length);
  let offset = archive.readUInt32LE(end + 16);
  for (const path of files) {
    assert.doesNotMatch(
      path,
      /(?:^|\/)(?:target|dist|node_modules|\.git|[^/]*\.library)\/|\.(?:exe|cmd|html|wasm)$/i,
    );
    assert.equal(archive.readUInt32LE(offset), 0x02014b50);
    const nameLength = archive.readUInt16LE(offset + 28);
    const name = archive.toString('utf8', offset + 46, offset + 46 + nameLength);
    assert.equal(name, 'Qitu/' + path);
    const header = archive.readUInt32LE(offset + 42);
    assert.equal(archive.readUInt32LE(header), 0x04034b50);
    const start = header + 30 + nameLength;
    const bytes = inflateRawSync(
      archive.subarray(start, start + archive.readUInt32LE(offset + 20)),
    );
    assert.equal(crc32(bytes), archive.readUInt32LE(offset + 16));
    assert.deepEqual(bytes, await readFile(path), path);
    offset += 46 + nameLength;
  }
  assert.equal(offset, end);
});
