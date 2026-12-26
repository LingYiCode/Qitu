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

async function packageVersions() {
  // Ask Cargo for the value compiled into the About dialog. No dependency
  // downloads or build scripts are needed in the verification job.
  const { packages } = JSON.parse(
    execFileSync('cargo', [
      'metadata',
      '--locked',
      '--offline',
      '--no-deps',
      '--manifest-path',
      'viewer/Cargo.toml',
      '--format-version',
      '1',
    ]),
  );
  return {
    viewer: packages.find((pkg) => pkg.name === 'qitu-view')?.version,
    npm: JSON.parse(await readFile('package.json', 'utf8')).version,
  };
}

export async function verifyReleaseRef(ref, versions = packageVersions) {
  const prefix = 'refs/tags/';
  if (!ref?.startsWith(prefix)) return 'none';
  const tag = ref.slice(prefix.length);
  const channel = releaseChannel(tag);
  assert.notEqual(channel, 'none', '发布标签必须是 v 开头的语义版本号');
  const { viewer, npm } = await versions();
  assert.equal(tag, 'v' + viewer, '标签与 viewer/Cargo.toml 不一致，程序中的源码链接会失效');
  assert.equal(tag, 'v' + npm, '标签与 package.json 版本不一致');
  return channel;
}

// Only DLL names from the PE import table count. Windows supplies msvcrt.dll
// and the Universal CRT, unlike the versioned Visual C++ redistributables.
export function checkWindowsImports(headers) {
  const imports = [...headers.matchAll(/^[ \t]*DLL Name:[ \t]+([^\r\n]+)$/gm)].map((m) =>
    m[1].trim(),
  );
  assert(imports.length, '未能读取 Qitu.exe 的 PE 导入表');
  const runtime = /^(?:vcruntime|msvc[prm]|vccorlib|concrt|vcamp|vcomp)\d+\w*\.dll$/i;
  const extra = imports.filter((name) => runtime.test(name));
  assert(!extra.length, 'Qitu.exe 依赖额外的 Visual C++ 运行库 ' + extra.join(', '));
}

// Read only named entries on the Ubuntu verifier. Never execute a downloaded
// binary or extract a package into the checkout, even for a pull request.
export async function verifyPackages(root) {
  const windows = join(root, 'Qitu-Windows-x86_64');
  const linux = join(root, 'Qitu-Linux-x86_64');
  const read = (cmd, args) =>
    execFileSync(cmd, args, { maxBuffer: 256 * 1024 * 1024, env: { ...process.env, LC_ALL: 'C' } });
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
      checkWindowsImports(read('objdump', ['-p', join(windows, 'Qitu.exe')]).toString());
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
  const channel = await verifyReleaseRef(process.env.GITHUB_REF);
  await verifyPackages('packages');
  if (process.env.GITHUB_OUTPUT)
    await appendFile(process.env.GITHUB_OUTPUT, `channel=${channel}\n`);
}
