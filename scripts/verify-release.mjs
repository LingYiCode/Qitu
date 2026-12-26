// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { appendFile, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { sources } from './sources.mjs';

export function releaseChannel(tag) {
  const number = '(?:0|[1-9][0-9]*)';
  const item = `(?:${number}|[0-9]*[a-zA-Z-][a-zA-Z0-9-]*)`;
  const pre = `(-${item}(?:\\.${item})*)?`;
  const metadata = '(?:\\+[a-zA-Z0-9-]+(?:\\.[a-zA-Z0-9-]+)*)?';
  const version = new RegExp(`^v${number}\\.${number}\\.${number}${pre}${metadata}$`).exec(tag);
  if (!version) return 'none';
  return version[1] ? 'prerelease' : 'stable';
}

// Read only named entries on the Ubuntu verifier. Never execute a downloaded
// binary or extract a package into the checkout, even for a pull request.
export async function verifyPackages(root) {
  const windows = join(root, 'Qitu-Windows-x86_64');
  const linux = join(root, 'Qitu-Linux-x86_64');
  const read = (cmd, args) => execFileSync(cmd, args, { maxBuffer: 256 * 1024 * 1024 });
  const entries = (cmd, args) => read(cmd, args).toString().trimEnd().split('\n').sort();
  const license = await readFile('LICENSE');
  const readme = await readFile('viewer/desktop.md');
  const paths = await sources();

  for (const dir of [windows, linux]) {
    execFileSync('sha256sum', ['--check', '--strict', 'SHA256SUMS'], {
      cwd: dir,
      stdio: 'inherit',
    });
    const source = join(dir, 'Qitu-source.zip');
    assert((await readFile(join(dir, 'LICENSE'))).equals(license), '许可文件与仓库不一致');
    assert.deepEqual(
      entries('unzip', ['-Z1', source]),
      paths.map((file) => 'Qitu/' + file),
    );
    for (const file of paths) {
      const packed = read('unzip', ['-p', source, 'Qitu/' + file]);
      assert(packed.equals(await readFile(file)), `${source} 中的 ${file} 与仓库不一致`);
    }
    const win = dir === windows;
    const archive = join(dir, win ? 'Qitu-portable.zip' : 'Qitu-Linux-x86_64.tar.gz');
    const notice = win ? 'Qitu-THIRD-PARTY.txt' : 'Qitu-Linux-THIRD-PARTY.txt';
    const shared = ['LICENSE', 'README.md', 'Qitu-source.zip', notice];
    const extra = win ? ['Qitu.exe', 'Qitu.portable'] : ['', 'Qitu', 'Qitu.desktop', 'Qitu.svg'];
    const names = win ? entries('unzip', ['-Z1', archive]) : entries('tar', ['-tzf', archive]);
    assert.deepEqual(names, [...shared, ...extra].map((file) => 'Qitu/' + file).sort());
    if (win) {
      const marker = read('unzip', ['-p', archive, 'Qitu/Qitu.portable']);
      assert(marker.equals(Buffer.from('Qitu portable v1\n', 'ascii')), 'Windows 便携模式标记无效');
      shared.push('Qitu.exe');
    } else assert.match(read('tar', ['-tvzf', archive, 'Qitu/Qitu']).toString(), /^-rwxr-xr-x /);
    for (const file of shared) {
      const packed = win
        ? read('unzip', ['-p', archive, 'Qitu/' + file])
        : read('tar', ['-xOzf', archive, 'Qitu/' + file]);
      const expected = file === 'README.md' ? readme : await readFile(join(dir, file));
      assert(packed.length && packed.equals(expected), `${archive} 中的 ${file} 不一致`);
    }
  }
}

if (import.meta.main) {
  await verifyPackages('packages');
  const channel = releaseChannel(process.env.GITHUB_REF_NAME);
  if (process.env.GITHUB_OUTPUT)
    await appendFile(process.env.GITHUB_OUTPUT, `channel=${channel}\n`);
}
