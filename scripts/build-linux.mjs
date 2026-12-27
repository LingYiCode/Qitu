// SPDX-License-Identifier: AGPL-3.0-only
import { execFile } from 'node:child_process';
import { chmod, mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs, promisify } from 'node:util';
import { buildLinuxInstaller } from './install/linux.mjs';
import { publishDesktop, version } from './desktop-output.mjs';
import { compileViewer, sourceArchive } from './build-viewer.mjs';

const target = 'x86_64-unknown-linux-gnu';
const archiveName = 'Qitu-Linux-x86_64.tar.gz';
const portableName = 'Qitu-Linux-x86_64-portable.tar.gz';
const noticesName = 'Qitu-Linux-THIRD-PARTY.txt';
const desktop = `[Desktop Entry]
Type=Application
Name=栖图 Qitu
GenericName=离线图片素材管理器
Comment=浏览、标注和整理本地图片
Exec=Qitu
Icon=Qitu
Terminal=false
Categories=Graphics;Photography;
StartupWMClass=Qitu
`;

export function linuxOptions(args) {
  const { values } = parseArgs({
    args,
    options: { offline: { type: 'boolean' }, target: { type: 'string', default: target } },
  });
  if (values.target !== target) throw new Error('不支持的 Linux 目标 ' + values.target);
  const manifest = ['--manifest-path', 'viewer/Cargo.toml', '--locked'];
  if (values.offline) manifest.push('--offline');
  return {
    binary: 'Qitu',
    target,
    metadata: ['metadata', ...manifest, '--format-version', '1', '--filter-platform', target],
    build: ['build', ...manifest, '--release', '--bin', 'Qitu', '--target', target],
  };
}

export function checkLinuxExecutable(exe) {
  // ELF64, little-endian, x86-64. A Linux PIE uses ET_DYN like a shared object,
  // so also check that the entry point is backed by executable file bytes.
  if (
    exe.length < 64 ||
    exe.readUInt32LE(0) !== 0x464c457f ||
    exe[4] !== 2 ||
    exe[5] !== 1 ||
    exe[6] !== 1 ||
    ![0, 3].includes(exe[7]) ||
    ![2, 3].includes(exe.readUInt16LE(16)) ||
    exe.readUInt16LE(18) !== 62 ||
    exe.readUInt32LE(20) !== 1 ||
    exe.readUInt16LE(52) !== 64 ||
    exe.readUInt16LE(54) !== 56
  ) {
    throw new Error('未生成 Linux x86_64 ELF 可执行文件');
  }
  const entry = exe.readBigUInt64LE(24);
  const table = Number(exe.readBigUInt64LE(32));
  const end = table + exe.readUInt16LE(56) * 56;
  if (entry === 0n || table < 64 || end > exe.length) throw new Error('ELF 程序头无效');
  for (let offset = table; offset < end; offset += 56) {
    if (exe.readUInt32LE(offset) !== 1 || !(exe.readUInt32LE(offset + 4) & 1)) continue;
    const start = exe.readBigUInt64LE(offset + 8);
    const address = exe.readBigUInt64LE(offset + 16);
    const size = exe.readBigUInt64LE(offset + 32);
    if (size > exe.readBigUInt64LE(offset + 40) || start + size > BigInt(exe.length)) {
      throw new Error('ELF 可执行段已损坏');
    }
    if (entry >= address && entry < address + size) return;
  }
  throw new Error('ELF 入口不在可执行段内');
}

// Stage only the named files. Do not pick up other builds or user files in dist.
export async function linuxArchive(
  { exe, readme, license, notices, source },
  { portable = false } = {},
) {
  checkLinuxExecutable(exe);
  const logo = await readFile('viewer/src/logo.svg', 'utf8');
  const icon = `<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 40 40">
  <rect width="40" height="40" rx="9" fill="#5964bc"/>
  <g transform="translate(4 4)">${logo.trim()}</g>
</svg>
`;
  const files = {
    Qitu: exe,
    'README.md': readme,
    LICENSE: license,
    [noticesName]: notices,
    'Qitu-source.zip': source,
    'Qitu.desktop': desktop,
    'Qitu.svg': icon,
    // Only the portable distribution opts into the executable's local Data directory.
    ...(portable ? { 'Qitu.portable': 'Qitu portable v1\n' } : {}),
  };
  const stage = await mkdtemp(join(tmpdir(), 'qitu-linux-'));
  try {
    const root = join(stage, 'Qitu');
    await mkdir(root);
    await chmod(root, 0o755);
    for (const [name, contents] of Object.entries(files)) {
      const path = join(root, name);
      await writeFile(path, contents);
      await chmod(path, name === 'Qitu' ? 0o755 : 0o644);
    }
    const env = { ...process.env, LC_ALL: 'C' };
    delete env.TAR_OPTIONS;
    delete env.GZIP;
    await promisify(execFile)(
      'tar',
      [
        '--create',
        '--gzip',
        '--format=ustar',
        '--sort=name',
        '--mtime=@0',
        '--owner=0',
        '--group=0',
        '--numeric-owner',
        '--file',
        archiveName,
        'Qitu',
      ],
      { cwd: stage, env },
    );
    return await readFile(join(stage, archiveName));
  } finally {
    await rm(stage, { recursive: true, force: true });
  }
}

export async function writeLinuxBuild(output, files) {
  const payload = await linuxArchive(files);
  const artifacts = {
    [archiveName]: payload,
    [portableName]: await linuxArchive(files, { portable: true }),
    [noticesName]: files.notices,
    LICENSE: files.license,
    'Qitu-source.zip': files.source,
    Qitu: files.exe,
  };
  await mkdir(output, { recursive: true });
  // Replace the executable by rename, so a running development copy can stay open.
  const stage = await mkdtemp(join(output, '.qitu-linux-'));
  try {
    for (const [name, contents] of Object.entries(artifacts)) {
      await writeFile(join(stage, name), contents);
    }
    await chmod(join(stage, 'Qitu'), 0o755);
    for (const name of Object.keys(artifacts)) {
      await rename(join(stage, name), join(output, name));
    }
  } finally {
    await rm(stage, { recursive: true, force: true });
  }
  return payload.length;
}

async function buildLinux() {
  const options = linuxOptions(process.argv.slice(2));
  const { notices, targetDirectory } = await compileViewer(options);
  const exe = await readFile(join(targetDirectory, target, 'release', options.binary));
  const readme = await readFile('viewer/desktop.md');
  const license = await readFile('LICENSE');
  const source = await sourceArchive();
  const dir = resolve('dist/.build/linux');
  await writeLinuxBuild(dir, { exe, readme, license, notices, source });
  await buildLinuxInstaller({ dir, version: await version() });
  await publishDesktop(dir, {
    'Qitu-Linux-x86_64-Setup.run': 'Qitu-Linux-x86_64-Setup.run',
    [portableName]: portableName,
    [noticesName]: noticesName,
  });
  console.log('dist/Qitu-Linux-x86_64-Setup.run · Linux 当前用户安装向导');
}

if (import.meta.main) await buildLinux();
