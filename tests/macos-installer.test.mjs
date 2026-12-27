// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { checkMacEntries, checkMacInstaller } from '../scripts/verify-release.mjs';
import { macOptions, targets } from '../scripts/build-macos.mjs';
import { distribution, macIcon, macPackage } from '../scripts/install/macos.mjs';

test('the macOS installer targets one application in the current user domain', () => {
  const xml = distribution('0.5.0');
  assert.equal(macPackage, 'Qitu-macOS-Universal.pkg');
  assert.deepEqual(xml.match(/<domains\b[^>]*>/g), [
    '<domains enable_anywhere="false" enable_localSystem="false" enable_currentUserHome="true"/>',
  ]);
  assert.match(xml, /<title>栖图 Qitu 0\.5\.0<\/title>/);
  assert.match(xml, /hostArchitectures="arm64,x86_64"/);
  assert.match(xml, /require-scripts="false"/);
  assert.match(xml, /<os-version min="13\.0"/);
  assert.doesNotMatch(xml, /customLocation=|<script\b|auth="root"/);
  assert.equal(xml.match(/>Qitu\.pkg</g)?.length, 1);
  for (const value of ['v1', '1.0', '01.0.0', '1.0.0"</title>', '1.2.3\n']) {
    assert.throws(() => distribution(value), /版本/);
  }
});

test('both macOS targets compile the same manager and read locked target metadata', () => {
  assert.deepEqual(targets, ['aarch64-apple-darwin', 'x86_64-apple-darwin']);
  for (const target of targets) {
    const { binary, build, metadata } = macOptions(target, true);
    assert.equal(binary, 'Qitu');
    assert.deepEqual(build.slice(-5), ['--release', '--bin', binary, '--target', target]);
    assert.deepEqual(metadata.slice(-2), ['--filter-platform', target]);
    for (const args of [build, metadata]) {
      assert(args.includes('--locked') && args.includes('--offline'));
    }
    assert(!macOptions(target).build.includes('--offline'));
  }
  assert.throws(() => macOptions('x86_64-pc-windows-gnu'), /目标/);
});

test('Finder icon contains the original square PNG frames at 1x and 2x', async () => {
  const source = await readFile('viewer/src/QituView.ico');
  const icon = macIcon(source);
  assert.equal(icon.toString('ascii', 0, 4), 'icns');
  assert.equal(icon.readUInt32BE(4), icon.length);
  const frames = new Map();
  let offset = 8;
  while (offset < icon.length) {
    const type = icon.toString('ascii', offset, offset + 4);
    const size = icon.readUInt32BE(offset + 4);
    assert(size > 32 && offset + size <= icon.length);
    const png = icon.subarray(offset + 8, offset + size);
    assert(source.includes(png));
    assert.equal(png.readUInt32BE(0), 0x89504e47);
    assert.equal(png.readUInt32BE(16), png.readUInt32BE(20));
    assert(!frames.has(type));
    frames.set(type, png.readUInt32BE(16));
    offset += size;
  }
  assert.deepEqual(Object.fromEntries(frames), {
    icp4: 16,
    icp5: 32,
    icp6: 64,
    ic07: 128,
    ic08: 256,
    ic11: 32,
    ic12: 64,
    ic13: 256,
  });
  assert.throws(() => macIcon(Buffer.alloc(4)), /格式/);
  assert.throws(() => macIcon(source.subarray(0, -1)));
  const empty = Buffer.from(source);
  empty.writeUInt16LE(0, 4);
  assert.throws(() => macIcon(empty), /图标帧/);
});

test('XAR checks accept 7-Zip 23 and 26 listings and reject ambiguous installer entries', () => {
  for (const typed of [false, true]) {
    function row(path, type = 'file') {
      const size = type === 'directory' ? '' : '1024';
      const mode =
        type === 'directory' ? 'drwx------' : path === 'Qitu.pkg/Payload' ? '-rw-r--r--' : '';
      const fields = [
        `Path = ${path}`,
        `Size = ${size}`,
        `Packed Size = ${size}`,
        `Mode = ${mode}`,
      ];
      if (typed) fields.push(`Type = ${type}`, 'Symbolic Link = ');
      fields.push(type === 'file' ? 'Method = zlib' : 'Method = ');
      return fields.join('\n');
    }
    const base = [
      row('Distribution'),
      row('Resources', 'directory'),
      row('Resources/License.txt'),
      row('Resources/Welcome.html'),
      row('Resources/Finish.html'),
      row('Qitu.pkg', 'directory'),
      row('Qitu.pkg/Bom'),
      row('Qitu.pkg/PackageInfo'),
      row('Qitu.pkg/Payload'),
    ];
    const toc = row('[TOC].xml', '');
    const list = [...base, toc].join('\n\n');
    checkMacEntries(list + '\n\n');
    checkMacEntries(base.join('\n\n').replaceAll('\n', '\r\n'));
    for (const changed of [
      base.slice(0, -1).join('\n\n'),
      list.replace('Qitu.pkg/Payload', 'Qitu.pkg/../Payload'),
      list.replace('Qitu.pkg/Payload', 'Qitu.pkg/PayloadQitu.pkg/Payload'),
      list.replace('drwx------', '-rw-------'),
      list.replace('-rw-r--r--', 'lrwxrwxrwx'),
      list.replace('Size = 1024', 'Size = 0'),
      list.replace(toc, row('[TOC].xml')),
      ...[base[0], base[7], base[8], toc, row('Qitu.pkg/Scripts')].map(
        (entry) => list + '\n\n' + entry,
      ),
    ])
      assert.throws(() => checkMacEntries(changed));
    if (typed) assert.throws(() => checkMacEntries(list.replace('Type = file', 'Type = symlink')));
  }
});

test('release checks reject system installs, scripts, wrong bundle and version', () => {
  const version = '0.5.0';
  const xml = distribution(version);
  const info =
    '<pkg-info relocatable="false" identifier="io.github.LingYiCode.Qitu" version="0.5.0" install-location="/Applications"><bundle path="./Qitu.app"/></pkg-info>';
  checkMacInstaller(xml, info, version);
  assert.throws(() => checkMacInstaller(xml, info, '0.5.1'), /版本/);
  for (const changed of [
    xml.replace('enable_currentUserHome="true"', 'enable_currentUserHome="false"'),
    xml.replace('enable_localSystem="false"', 'enable_localSystem="true"'),
    xml.replace('enable_anywhere="false"', 'enable_anywhere="true"'),
    xml.replace('<options', '<domains/><options'),
    xml.replace('<choice ', '<choice customLocation="/Applications" '),
    xml.replace('require-scripts="false"', 'require-scripts="true"'),
    xml.replace('arm64,x86_64', 'x86_64'),
    xml.replace('<title>', '<script/><title>'),
  ])
    assert.throws(() => checkMacInstaller(changed, info, version));
  for (const changed of [
    info.replace('relocatable="false"', 'relocatable="true"'),
    info.replace('/Applications', '/Applications/Utilities'),
    info.replace('Qitu.app', 'Other.app'),
    info.replace('<bundle', '<scripts/><bundle'),
  ])
    assert.throws(() => checkMacInstaller(xml, changed, version));
});
