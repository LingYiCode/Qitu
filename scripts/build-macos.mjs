// SPDX-License-Identifier: AGPL-3.0-only
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { compileViewer, sourceArchive } from './build-viewer.mjs';
import { buildMacInstaller, macNotices } from './install/macos.mjs';

export const targets = ['aarch64-apple-darwin', 'x86_64-apple-darwin'];

export function macOptions(target, offline = false) {
  if (!targets.includes(target)) throw new Error('不支持的 macOS 目标 ' + target);
  const manifest = ['--manifest-path', 'viewer/Cargo.toml', '--locked'];
  if (offline) manifest.push('--offline');
  return {
    target,
    binary: 'Qitu',
    metadata: ['metadata', ...manifest, '--format-version', '1', '--filter-platform', target],
    build: ['build', ...manifest, '--release', '--bin', 'Qitu', '--target', target],
  };
}

export async function buildMac(offline) {
  if (process.platform !== 'darwin') throw new Error('请在安装了 Xcode 的 macOS 机器上打包。');
  process.env.MACOSX_DEPLOYMENT_TARGET = '13.0';
  const { version } = JSON.parse(await readFile('package.json', 'utf8'));
  const executables = [],
    notices = [];
  for (const target of targets) {
    const result = await compileViewer(macOptions(target, offline));
    executables.push(join(result.targetDirectory, target, 'release', 'Qitu'));
    notices.push(result.notices, Buffer.from('\n\n'));
  }
  await mkdir('dist', { recursive: true });
  await copyFile('LICENSE', 'dist/LICENSE');
  await writeFile('dist/Qitu-source.zip', await sourceArchive());
  await writeFile(join('dist', macNotices), Buffer.concat(notices));
  await buildMacInstaller({ dir: 'dist', version, executables });
}

if (import.meta.main) {
  const { values } = parseArgs({ options: { offline: { type: 'boolean' } } });
  await buildMac(values.offline);
}
