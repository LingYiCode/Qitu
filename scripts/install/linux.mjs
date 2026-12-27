// SPDX-License-Identifier: AGPL-3.0-only
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmod, lstat, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { isAbsolute, join } from 'node:path';
import { parseArgs } from 'node:util';
import { releaseChannel } from '../release-channel.mjs';

const name = 'Qitu-Linux-x86_64';
const files = [
  'Qitu',
  'Qitu.svg',
  'Qitu.desktop',
  'README.md',
  'LICENSE',
  'Qitu-Linux-THIRD-PARTY.txt',
  'Qitu-source.zip',
];

// Inspect the release in memory. Never extract a downloaded binary on the builder.
// A plain name listing alone would also accept links, devices and duplicate entries.
export function checkArchive(input) {
  const env = { ...process.env, LC_ALL: 'C' };
  delete env.TAR_OPTIONS;
  delete env.GZIP;
  const list = execFileSync('tar', ['-tzvf', '-', '--numeric-owner', '--quoting-style=escape'], {
    input,
    env,
    encoding: 'utf8',
  });
  const expected = new Set(['Qitu/', ...files.map((file) => 'Qitu/' + file)]);
  const sizes = new Map();
  for (const line of list.slice(0, -1).split('\n')) {
    const row = /^([d-][rwx-]{9})\s+\d+\/\d+\s+(\d+)\s+\S+\s+\S+ (Qitu\/\S*)$/.exec(line);
    if (!row || !expected.delete(row[3])) throw new Error('Linux 发布包包含意外条目 ' + line);
    const [, mode, size, path] = row;
    if (
      (path === 'Qitu/' ? mode[0] !== 'd' : mode[0] !== '-' || !Number(size)) ||
      (path === 'Qitu/Qitu' && mode[3] !== 'x')
    )
      throw new Error('Linux 发布包条目无效 ' + path);
    if (path !== 'Qitu/') sizes.set(path, Number(size));
  }
  if (expected.size) throw new Error('Linux 发布包缺少 ' + [...expected].join(', '));
  // tar -O concatenates members in archive order. Inspect the payload without
  // executing it or trusting a file of the right name to be an x86_64 build.
  const data = execFileSync('tar', ['-xOzf', '-'], { input, env, maxBuffer: 256 * 1024 * 1024 });
  const members = new Map();
  let start = 0;
  for (const [path, size] of sizes) {
    const file = data.subarray(start, start + size);
    members.set(path.slice('Qitu/'.length), file);
    start += size;
    if (
      path === 'Qitu/Qitu' &&
      (file.length < 64 ||
        file.readUInt32LE(0) !== 0x464c457f ||
        file[4] !== 2 ||
        file[5] !== 1 ||
        ![2, 3].includes(file.readUInt16LE(16)) ||
        file.readUInt16LE(18) !== 62)
    )
      throw new Error('Qitu 必须是 Linux x86_64 ELF 程序');
    if (path === 'Qitu/Qitu-source.zip' && (file.length < 4 || file.readUInt32LE(0) !== 0x04034b50))
      throw new Error('缺少 ZIP 源码包');
    if (path === 'Qitu/LICENSE' && !file.includes('GNU AFFERO GENERAL PUBLIC LICENSE'))
      throw new Error('缺少 AGPL 许可');
  }
  if (data.length !== start) throw new Error('Linux 发布包内容不完整');
  return members;
}

export async function installerHeader(payload, version) {
  const template =
    (await readFile(new URL('./linux.sh', import.meta.url), 'utf8')).trimEnd() + '\n';
  const header = template
    .replace('@VERSION@', version)
    .replace('@FILES@', files.join(' '))
    .replace('@SHA256@', createHash('sha256').update(payload).digest('hex'))
    .replace('@PAYLOAD_LINE@', String(template.split('\n').length));
  return Buffer.from(header);
}

export async function buildLinuxInstaller({ dir, version }) {
  if (typeof dir !== 'string' || !isAbsolute(dir)) throw new Error('--dir 需要发布目录的绝对路径');
  if (
    typeof version !== 'string' ||
    version.length > 80 ||
    releaseChannel('v' + version) === 'none'
  )
    throw new Error('--version 需要语义版本号');
  const archive = join(dir, name + '.tar.gz');
  if (!(await lstat(archive)).isFile()) throw new Error('Linux 发布包必须是常规文件');
  const payload = await readFile(archive);
  checkArchive(payload);
  const header = await installerHeader(payload, version);
  const stage = await mkdtemp(join(dir, '.qitu-linux-setup-'));
  const out = join(dir, name + '-Setup.run');
  try {
    const temp = join(stage, 'setup.run');
    await writeFile(temp, Buffer.concat([header, payload]));
    await chmod(temp, 0o755);
    await rename(temp, out);
  } finally {
    await rm(stage, { force: true, recursive: true });
  }
  return out;
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: { dir: { type: 'string' }, version: { type: 'string' } },
  });
  console.log(await buildLinuxInstaller(values));
}
