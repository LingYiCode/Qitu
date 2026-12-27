// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { tmpdir } from 'node:os';
import { appendFile, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { checkArchive, installerHeader } from './install/linux.mjs';
import { releaseChannel } from './release-channel.mjs';
import { sources } from './sources.mjs';

export { releaseChannel };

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

// Inspect the exact allowlist. Do not run a downloaded installer or use
// unchecked filenames from a checksum manifest as local input paths.
async function verifyHashes(dir, files) {
  const assets = ['LICENSE', 'Qitu-source.zip', ...files];
  assert.deepEqual((await readdir(dir)).sort(), [...assets, 'SHA256SUMS'].sort());
  const sums = (await readFile(join(dir, 'SHA256SUMS'), 'utf8')).trimEnd().split(/\r?\n/);
  assert.equal(sums.length, assets.length);
  for (const name of assets) {
    const bytes = await readFile(join(dir, name));
    assert(bytes.length, name);
    const hash = createHash('sha256').update(bytes).digest('hex');
    assert(sums.includes(hash + '  ' + name) || sums.includes(hash + ' *' + name), name);
  }
}

function read(cmd, args) {
  return execFileSync(cmd, args, {
    maxBuffer: 256 * 1024 * 1024,
    env: { ...process.env, LC_ALL: 'C' },
  });
}
function entries(cmd, args) {
  return read(cmd, args).toString().trimEnd().split('\n').sort();
}
const marker = Buffer.from('Qitu portable v1\n', 'ascii');

async function checkWindows(dir, readme) {
  const notice = 'Qitu-THIRD-PARTY.txt';
  const archive = join(dir, 'Qitu-portable.zip');
  const setup = join(dir, 'Qitu.exe');
  const files = ['LICENSE', 'Qitu-source.zip', notice, 'Qitu.exe'];
  const packed = (name) => read('unzip', ['-p', archive, 'Qitu/' + name]);
  assert.deepEqual(
    entries('unzip', ['-Z1', archive]),
    [...files, 'Qitu.portable', 'README.md'].map((name) => 'Qitu/' + name).sort(),
  );
  assert(packed('README.md').equals(readme));
  assert(packed('Qitu.portable').equals(marker), 'Windows 便携标记损坏');
  const wizard = await readFile(setup);
  assert(
    wizard.includes('asInvoker') &&
      !wizard.includes('requireAdministrator') &&
      wizard.includes(Buffer.from('栖图安装向导', 'utf16le')),
    '缺少当前用户安装向导',
  );
  for (const name of files) {
    const file = packed(name);
    const installed = read('7z', ['e', '-so', setup, '.qitu-setup/' + name]);
    assert(file.length && file.equals(installed), '安装版和便携版不一致 ' + name);
    if (name !== 'Qitu.exe') assert(file.equals(await readFile(join(dir, name))), name);
  }
  const tmp = await mkdtemp(join(tmpdir(), 'qitu-imports-'));
  try {
    const exe = join(tmp, 'Qitu.exe');
    await writeFile(exe, packed('Qitu.exe'));
    checkWindowsImports(read('objdump', ['-p', exe]).toString());
  } finally {
    await rm(tmp, { recursive: true, force: true });
  }
}

async function checkLinux(dir, readme, version) {
  const setup = await readFile(join(dir, 'Qitu-Linux-x86_64-Setup.run'));
  const start = setup.indexOf(Buffer.from([0x1f, 0x8b, 0x08]));
  assert(start > 0, '找不到 Linux 安装包内容');
  const payload = setup.subarray(start);
  assert(
    setup.subarray(0, start).equals(await installerHeader(payload, version)),
    'Linux 安装器或内置校验值不匹配',
  );
  const members = checkArchive(payload);
  const archive = join(dir, 'Qitu-Linux-x86_64-portable.tar.gz');
  assert.deepEqual(
    entries('tar', ['-tzf', archive]),
    ['', 'Qitu.portable', ...members.keys()].map((f) => 'Qitu/' + f).sort(),
  );
  assert.match(read('tar', ['-tvzf', archive, 'Qitu/Qitu']).toString(), /^-rwxr-xr-x /);
  const packed = (name) => read('tar', ['-xOzf', archive, 'Qitu/' + name]);
  assert(packed('Qitu.portable').equals(marker), 'Linux 便携标记损坏');
  for (const [name, content] of members) {
    assert(packed(name).equals(content), '安装版和便携版不一致 ' + name);
    if (['LICENSE', 'Qitu-source.zip', 'Qitu-Linux-THIRD-PARTY.txt'].includes(name))
      assert(content.equals(await readFile(join(dir, name))), name);
  }
  assert(members.get('README.md').equals(readme));
}

export function checkMacInstaller(xml, info, version) {
  const domains = xml.match(/<domains\b[^>]*>/g);
  assert.equal(domains?.length, 1, 'macOS 必须只有一个安装域');
  assert.match(domains[0], /\benable_currentUserHome="true"/);
  assert.match(domains[0], /\benable_anywhere="false"/);
  assert.match(domains[0], /\benable_localSystem="false"/);
  assert.match(xml, /<options\b[^>]*\brequire-scripts="false"/);
  assert.match(xml, /<options\b[^>]*\bhostArchitectures="arm64,x86_64"/);
  assert.match(xml, /<os-version\b[^>]*\bmin="13\.0"/);
  assert.doesNotMatch(xml, /\bcustomLocation\s*=|<script\b/);
  const pkg = info.match(/<pkg-info\b[^>]*>/g);
  assert.equal(pkg?.length, 1);
  assert.match(pkg[0], /\bidentifier="io\.github\.LingYiCode\.Qitu"/);
  assert.match(pkg[0], /\binstall-location="\/Applications"/);
  assert.match(pkg[0], /\brelocatable="false"/);
  assert(pkg[0].includes(' version="' + version + '"'), 'macOS 安装包版本不匹配');
  assert.match(info, /<bundle\b[^>]*\bpath="\.\/Qitu\.app"/);
  assert.doesNotMatch(info, /<scripts?\b/);
}

// Inspect the outer XAR only. Autodetection can descend into Payload, and
// libarchive 3.7.2 can concatenate a nested member's name with itself.
export function checkMacEntries(list) {
  const expected = new Map([
    ['Distribution', 'file'],
    ['Qitu.pkg', 'directory'],
    ['Qitu.pkg/Bom', 'file'],
    ['Qitu.pkg/Payload', 'file'],
    ['Qitu.pkg/PackageInfo', 'file'],
    ['Resources', 'directory'],
    ['Resources/Welcome.html', 'file'],
    ['Resources/License.txt', 'file'],
    ['Resources/Finish.html', 'file'],
  ]);
  let toc = false;
  for (const block of list.replaceAll('\r\n', '\n').split('\n\n')) {
    if (!block) continue;
    const fields = new Map();
    for (const line of block.split('\n')) {
      if (!line) continue;
      const sep = line.indexOf(' = ');
      const key = line.slice(0, sep);
      assert(sep > 0 && !fields.has(key), '无法识别 macOS 安装包条目');
      fields.set(key, line.slice(sep + 3));
    }
    const name = fields.get('Path');
    const mode = fields.get('Mode');
    const size = fields.get('Size');
    assert(!fields.get('Symbolic Link') && !fields.get('Hard Link'), 'macOS 安装包不能包含链接');
    const type = expected.get(name);
    if (name === '[TOC].xml') {
      // 7-Zip may expose its own in-memory XML table as an untyped entry.
      assert(
        !toc && !fields.get('Type') && !fields.get('ID') && !fields.get('Offset'),
        'XAR 目录异常',
      );
      assert(mode === '' && fields.get('Method') === '' && size === fields.get('Packed Size'));
      assert.match(size, /^[1-9]\d*$/);
      toc = true;
      continue;
    }
    assert(expected.delete(name), 'macOS 安装包条目异常 ' + name);
    // Ubuntu 24.04 ships 7-Zip 23, which only reports Mode and Size.
    if (fields.has('Type')) assert.equal(fields.get('Type'), type, name);
    if (type === 'directory') assert(mode.startsWith('d') && size === '', name);
    else {
      assert(mode === '' || mode.startsWith('-'), name);
      assert.match(size, /^[1-9]\d*$/, name);
    }
  }
  assert.equal(expected.size, 0, 'macOS 安装包缺少 ' + [...expected.keys()].join(', '));
}

function checkMac(dir, version) {
  const installer = join(dir, 'Qitu-macOS-Universal.pkg');
  checkMacEntries(read('7z', ['l', '-slt', '-ba', '-tXar', installer]).toString());
  const member = (name) => read('7z', ['e', '-so', '-tXar', installer, name]).toString();
  checkMacInstaller(member('Distribution'), member('Qitu.pkg/PackageInfo'), version);
}

export async function verifyPackages(root) {
  const windows = join(root, 'Qitu-Windows-x86_64');
  const linux = join(root, 'Qitu-Linux-x86_64');
  const mac = join(root, 'Qitu-macOS-Universal');
  const license = await readFile('LICENSE');
  const readme = await readFile('viewer/desktop.md');
  const paths = await sources();

  await verifyHashes(windows, ['Qitu.exe', 'Qitu-portable.zip', 'Qitu-THIRD-PARTY.txt']);
  await verifyHashes(linux, [
    'Qitu-Linux-x86_64-Setup.run',
    'Qitu-Linux-x86_64-portable.tar.gz',
    'Qitu-Linux-THIRD-PARTY.txt',
  ]);
  await verifyHashes(mac, ['Qitu-macOS-Universal.pkg', 'Qitu-macOS-THIRD-PARTY.txt']);
  for (const dir of [windows, linux, mac]) {
    const source = join(dir, 'Qitu-source.zip');
    assert((await readFile(join(dir, 'LICENSE'))).equals(license), '许可文件与仓库不一致');
    assert.deepEqual(
      entries('unzip', ['-Z1', source]),
      paths.map((file) => 'Qitu/' + file),
    );
    for (const file of paths) {
      const packed = read('unzip', ['-p', source, 'Qitu/' + file]);
      assert(packed.equals(await readFile(file)), source + ' 中的 ' + file + ' 与仓库不一致');
    }
  }
  await checkWindows(windows, readme);
  const { viewer } = await packageVersions();
  await checkLinux(linux, readme, viewer);
  checkMac(mac, viewer);
}

if (import.meta.main) {
  const channel = await verifyReleaseRef(process.env.GITHUB_REF);
  await verifyPackages('packages');
  if (process.env.GITHUB_OUTPUT)
    await appendFile(process.env.GITHUB_OUTPUT, `channel=${channel}\n`);
}
