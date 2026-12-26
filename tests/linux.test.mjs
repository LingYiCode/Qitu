// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, readdir, rm, stat } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { checkLinuxExecutable, linuxArchive, linuxOptions } from '../scripts/build-linux.mjs';
import { sourceArchive } from '../scripts/build-viewer.mjs';

test('Linux builds the native manager and collects notices with the same locked target', async () => {
  const pkg = JSON.parse(await readFile('package.json', 'utf8'));
  assert.equal(pkg.scripts['build:linux'], 'node scripts/build-linux.mjs');
  const { binary, target, metadata, build } = linuxOptions(['--offline']);
  assert.equal(binary, 'Qitu');
  assert.equal(target, 'x86_64-unknown-linux-gnu');
  assert.equal(build[build.indexOf('--bin') + 1], binary);
  assert.equal(build[build.indexOf('--target') + 1], target);
  assert.equal(metadata[metadata.indexOf('--filter-platform') + 1], target);
  assert(build.includes('--release'));
  for (const command of [metadata, build]) {
    assert(command.includes('--locked') && command.includes('--offline'));
    assert(command.includes('viewer/Cargo.toml'));
  }
  assert(!linuxOptions([]).build.includes('--offline'));
  assert.throws(() => linuxOptions(['--target', 'x86_64-pc-windows-msvc']));
  assert.throws(() => linuxOptions(['--target', '../other']));
  assert.throws(() => linuxOptions(['--unlocked']));
});

// A single executable PT_LOAD segment, including the entry at offset 120.
function elf() {
  const bytes = Buffer.alloc(128);
  bytes.set([0x7f, 0x45, 0x4c, 0x46, 2, 1, 1]);
  bytes.writeUInt16LE(3, 16);
  bytes.writeUInt16LE(62, 18);
  bytes.writeUInt32LE(1, 20);
  bytes.writeBigUInt64LE(120n, 24);
  bytes.writeBigUInt64LE(64n, 32);
  bytes.writeUInt16LE(64, 52);
  bytes.writeUInt16LE(56, 54);
  bytes.writeUInt16LE(1, 56);
  bytes.writeUInt32LE(1, 64);
  bytes.writeUInt32LE(5, 68);
  bytes.writeBigUInt64LE(128n, 96);
  bytes.writeBigUInt64LE(128n, 104);
  return bytes;
}

test('Linux package checks the ELF architecture and executable entry', () => {
  const exe = elf();
  checkLinuxExecutable(exe);
  exe.writeUInt16LE(2, 16);
  checkLinuxExecutable(exe);
  for (const size of [0, 64, 120]) {
    assert.throws(() => checkLinuxExecutable(exe.subarray(0, size)), /ELF/);
  }
  for (const [offset, value] of [
    [0, 0],
    [4, 1],
    [5, 2],
    [16, 1],
    [18, 183],
    [24, 0],
    [24, 128],
    [32, 63],
    [68, 4],
  ]) {
    const bad = elf();
    bad[offset] = value;
    assert.throws(() => checkLinuxExecutable(bad), /ELF/);
  }
});

test(
  'Linux tarball is reproducible and carries the executable, launcher and matching source',
  {
    skip: process.platform !== 'linux',
  },
  async (t) => {
    const dir = await mkdtemp(join(tmpdir(), 'qitu linux test '));
    t.after(() => rm(dir, { recursive: true, force: true }));
    const files = {
      exe: elf(),
      readme: await readFile('viewer/desktop.md'),
      license: await readFile('LICENSE'),
      notices: Buffer.from('Qitu · Linux'),
      source: await sourceArchive(),
    };
    const tar = await linuxArchive(files);
    assert.deepEqual(tar, await linuxArchive(files));
    execFileSync('tar', ['--extract', '--gzip', '--same-permissions', '--directory', dir], {
      input: tar,
    });
    assert.deepEqual(await readdir(dir), ['Qitu']);
    const root = join(dir, 'Qitu');
    const expected = {
      LICENSE: files.license,
      Qitu: files.exe,
      'Qitu-Linux-THIRD-PARTY.txt': files.notices,
      'Qitu-source.zip': files.source,
      'README.md': files.readme,
    };
    const names = [...Object.keys(expected), 'Qitu.desktop', 'Qitu.svg'].sort();
    assert.deepEqual((await readdir(root)).sort(), names);
    for (const name of names) {
      const path = join(root, name);
      const mode = (await stat(path)).mode & 0o777;
      assert.equal(mode, name === 'Qitu' ? 0o755 : 0o644);
      if (name in expected) assert.deepEqual(await readFile(path), expected[name]);
    }
    const desktop = await readFile(join(root, 'Qitu.desktop'), 'utf8');
    assert.match(desktop, /^Exec=Qitu$/m);
    assert.match(desktop, /^Icon=Qitu$/m);
    assert.match(desktop, /^Terminal=false$/m);
    const icon = await readFile(join(root, 'Qitu.svg'), 'utf8');
    assert(icon.includes((await readFile('viewer/src/logo.svg', 'utf8')).trim()));
    await assert.rejects(linuxArchive({ ...files, exe: Buffer.from('MZ') }), /ELF/);
  },
);
