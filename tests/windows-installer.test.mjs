// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { mkdtemp, readFile, readdir, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { buildWindowsInstaller } from '../scripts/install/windows.mjs';
import { zip } from '../scripts/zip.mjs';

const cli = 'scripts/install/windows.mjs';
const compiler = process.env.MAKENSIS || 'makensis';
const versionFlag = process.platform === 'win32' ? '/VERSION' : '-VERSION';

async function fixture(t) {
  const dir = await mkdtemp(join(tmpdir(), '栖图 setup $ '));
  t.after(() => rm(dir, { recursive: true, force: true }));
  // Minimal PE32+ GUI header, never executed.
  const exe = Buffer.alloc(512);
  exe.write('MZ');
  exe.writeUInt32LE(128, 60);
  exe.write('PE', 128);
  exe.writeUInt16LE(0x8664, 132);
  exe.writeUInt16LE(0x20b, 152);
  exe.writeUInt16LE(2, 220);
  const files = {
    'Qitu.exe': exe,
    LICENSE: await readFile('LICENSE'),
    'Qitu-source.zip': zip([{ name: 'Qitu/demo', contents: Buffer.from('source') }]),
    'Qitu-THIRD-PARTY.txt': Buffer.from('notices'),
    'Qitu-portable.zip': Buffer.from('keep portable archive'),
  };
  for (const [name, contents] of Object.entries(files)) await writeFile(join(dir, name), contents);
  return { dir, files };
}

test('Windows release CLI cannot redirect an install or build a test namespace', async (t) => {
  const { dir } = await fixture(t);
  const version = '0.4.0';
  await assert.rejects(buildWindowsInstaller({ dir: 'dist', version }), /绝对路径/);
  for (const invalid of ['0.3', 'v0.3.0', '65536.0.0', '0.3.0\n!include x', '0.4.0 /S']) {
    await assert.rejects(buildWindowsInstaller({ dir, version: invalid }), /版本/);
  }
  for (const testId of ['', dir, '..\\Programs', '0'.repeat(36)]) {
    await assert.rejects(buildWindowsInstaller({ dir, version, testId }), /UUID/);
  }
  const args = [cli, '--dir', dir, '--version', version, '--testId', randomUUID()];
  const result = spawnSync(process.execPath, args, { encoding: 'utf8' });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /ERR_PARSE_ARGS_UNKNOWN_OPTION/);
});

test('Windows packaging rejects mismatched payloads and preserves old outputs on failure', async (t) => {
  const { dir, files } = await fixture(t);
  const version = '0.2.0';
  const output = join(dir, 'Qitu-Setup.exe');
  await writeFile(output, 'previous release');
  for (const [name, contents] of Object.entries(files)) {
    if (name === 'Qitu-portable.zip') continue;
    await writeFile(join(dir, name), name === 'Qitu-THIRD-PARTY.txt' ? '' : 'bad');
    await assert.rejects(buildWindowsInstaller({ dir, version }), (err) =>
      err.message.includes(name),
    );
    await writeFile(join(dir, name), contents);
  }
  const result = spawnSync(process.execPath, [cli, '--dir', dir, '--version', version], {
    env: { ...process.env, MAKENSIS: join(dir, 'missing-makensis') },
  });
  assert.notEqual(result.status, 0);
  assert.equal(await readFile(output, 'utf8'), 'previous release');
  assert.deepEqual((await readdir(dir)).sort(), [...Object.keys(files), 'Qitu-Setup.exe'].sort());
  if (process.platform !== 'win32') {
    await rm(join(dir, 'LICENSE'));
    await symlink('Qitu.exe', join(dir, 'LICENSE'));
    await assert.rejects(buildWindowsInstaller({ dir, version }), /常规文件/);
  }
});

test('NSIS produces distinct current-user release and disposable test installers', async (t) => {
  const probe = spawnSync(compiler, [versionFlag]);
  if (probe.error?.code === 'ENOENT' && !process.env.MAKENSIS) return t.skip('NSIS 3 未安装');
  assert.equal(probe.status, 0);
  const { dir, files } = await fixture(t);
  const testId = randomUUID();
  const marker = Buffer.from('Qitu-Setup-Test-' + testId, 'utf16le');
  const version = '0.2.0';
  const cliRun = spawnSync(process.execPath, [cli, '--dir', dir, '--version', version], {
    env: { ...process.env, TEST_ID: testId },
    encoding: 'utf8',
  });
  assert.equal(cliRun.status, 0, cliRun.stderr);
  const release = await readFile(join(dir, 'Qitu-Setup.exe'));
  assert.ok(release.includes(Buffer.from(version, 'utf16le')));
  assert.ok(!release.includes(marker));
  const testPath = await buildWindowsInstaller({ dir, version: '0.4.0-rc.1', testId });
  assert.equal(testPath, join(dir, 'Qitu-Setup-Test.exe'));
  const isolated = await readFile(testPath);
  assert.ok(isolated.includes(marker));
  for (const installer of [release, isolated]) {
    assert.ok(installer.includes(Buffer.from('栖图安装向导', 'utf16le')));
    assert.ok(installer.includes('asInvoker'));
    assert.ok(!installer.includes('requireAdministrator'));
  }
  assert.deepEqual(await readFile(join(dir, 'Qitu-Setup.exe')), release);
  for (const [name, contents] of Object.entries(files)) {
    assert.deepEqual(await readFile(join(dir, name)), contents);
  }
});
