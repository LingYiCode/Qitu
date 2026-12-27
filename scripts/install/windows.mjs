// SPDX-License-Identifier: AGPL-3.0-only
// Assemble a previously built Windows release. No Rust build, network or npm packages.
import { execFile } from 'node:child_process';
import { copyFile, lstat, mkdtemp, open, rename, rm } from 'node:fs/promises';
import { isAbsolute, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs, promisify } from 'node:util';
import { releaseChannel } from '../release-channel.mjs';

const testUuid = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const script = fileURLToPath(new URL('windows.nsi', import.meta.url));
const icon = new URL('../../viewer/src/QituView.ico', import.meta.url);

function numericVersion(version) {
  if (
    typeof version !== 'string' ||
    version.length > 80 ||
    releaseChannel('v' + version) === 'none'
  )
    throw new Error('需要语义版本号，例如 0.4.0');
  const numbers = version.split(/[+-]/, 1)[0].split('.');
  if (numbers.some((part) => Number(part) > 65535)) throw new Error('Windows 版本字段超出范围');
  return numbers.join('.') + '.0';
}

async function header(dir, name) {
  const path = join(dir, name);
  const stat = await lstat(path);
  if (!stat.isFile() || !stat.size) throw new Error(name + ' 必须是非空常规文件');
  const file = await open(path);
  try {
    const { buffer, bytesRead } = await file.read(Buffer.alloc(4096));
    return buffer.subarray(0, bytesRead);
  } finally {
    await file.close();
  }
}

function verifyGui(exe, machine, name) {
  const offset = exe.length >= 64 ? exe.readUInt32LE(60) : 0;
  if (
    exe.toString('ascii', 0, 2) !== 'MZ' ||
    offset < 64 ||
    offset + 94 > exe.length ||
    exe.readUInt32LE(offset) !== 0x4550 ||
    exe.readUInt16LE(offset + 4) !== machine ||
    exe.readUInt16LE(offset + 24) !== (machine === 0x14c ? 0x10b : 0x20b) ||
    exe.readUInt16LE(offset + 92) !== 2
  )
    throw new Error(name + ' 不是预期架构的 Windows 图形程序');
}

// Only tests can opt into a separate, compile-time namespace. Never accept a
// destination path or a test switch in either the release CLI or the installer.
export async function buildWindowsInstaller({ dir, version, testId, arm64 = false }) {
  if (typeof dir !== 'string' || !isAbsolute(dir)) throw new Error('--dir 必须为绝对路径');
  const numeric = numericVersion(version);
  const test = testId !== undefined;
  if (test && (typeof testId !== 'string' || !testUuid.test(testId)))
    throw new Error('测试标识必须是小写 UUID v4');
  verifyGui(await header(dir, 'Qitu.exe'), arm64 ? 0xaa64 : 0x8664, 'Qitu.exe');
  const source = await header(dir, 'Qitu-source.zip');
  if (source.length < 4 || source.readUInt32LE(0) !== 0x04034b50)
    throw new Error('Qitu-source.zip 缺少 ZIP 文件头');
  if (!(await header(dir, 'LICENSE')).includes('GNU AFFERO GENERAL PUBLIC LICENSE'))
    throw new Error('LICENSE 缺少 AGPL 许可');
  await header(dir, 'Qitu-THIRD-PARTY.txt');

  const output = join(dir, test ? 'Qitu-Setup-Test.exe' : 'Qitu-Setup.exe');
  const stage = await mkdtemp(join(dir, '.qitu-setup-'));
  try {
    // All input paths in the script are fixed relative names. No path from
    // the calling shell is interpolated into an NSIS preprocessor directive.
    await copyFile(icon, join(stage, 'Qitu.ico'));
    const flag = process.platform === 'win32' ? '/' : '-';
    const args = ['V2', 'WX', 'NOCD', 'NOCONFIG', 'INPUTCHARSET'].map((option) => flag + option);
    args.push('UTF8', flag + 'DVERSION=' + version, flag + 'DPRODUCT_VERSION=' + numeric);
    if (arm64) args.push(flag + 'DARM64_APP');
    if (test) args.push(flag + 'DTEST_ID=' + testId);
    await promisify(execFile)(process.env.MAKENSIS || 'makensis', [...args, script], {
      cwd: stage,
      windowsHide: true,
    });
    verifyGui(await header(stage, 'Qitu-Setup.exe'), 0x14c, 'Qitu-Setup.exe');
    await rename(join(stage, 'Qitu-Setup.exe'), output);
    return output;
  } finally {
    await rm(stage, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: { dir: { type: 'string' }, version: { type: 'string' } },
  });
  console.log(await buildWindowsInstaller(values));
}
