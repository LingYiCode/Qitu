// SPDX-License-Identifier: AGPL-3.0-only
import { execFile, spawn } from 'node:child_process';
import { mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { parseArgs, promisify } from 'node:util';
import { syncUI } from './native-ui.mjs';
import { sources } from './sources.mjs';
import { zip } from './zip.mjs';

export function viewerOptions(args) {
  const { values } = parseArgs({
    args,
    options: {
      target: { type: 'string' },
      offline: { type: 'boolean' },
      desktop: { type: 'boolean' },
    },
  });
  const arch = process.arch === 'arm64' ? 'aarch64' : 'x86_64';
  const target = values.target ?? arch + '-pc-windows-msvc';
  if (!/^(?:x86_64-pc-windows-(?:msvc|gnu)|aarch64-pc-windows-msvc)$/.test(target)) {
    throw new Error('不支持的 Windows 目标 ' + target);
  }
  const manifest = ['--manifest-path', 'viewer/Cargo.toml', '--locked'];
  if (values.offline) manifest.push('--offline');
  const binary = values.desktop ? 'Qitu' : 'QituView';
  return {
    binary,
    target,
    metadata: ['metadata', ...manifest, '--format-version', '1', '--filter-platform', target],
    build: ['build', ...manifest, '--release', '--bin', binary, '--target', target],
  };
}

// Panic locations can otherwise bake local account names into release builds.
// Cargo's target config preserves linker/sysroot flags and paths with spaces.
export function remapPaths(target, output) {
  const paths = [
    [homedir(), '~'],
    [resolve(process.env.CARGO_HOME || join(homedir(), '.cargo')), 'cargo'],
    [output, 'target'],
    [process.cwd(), '.'],
  ];
  const flags = paths.map(([path, name]) => '--remap-path-prefix=' + path + '=' + name);
  return 'target.' + target + '.rustflags=' + JSON.stringify(flags);
}

const fallback = new Map([
  ['harfrust 0.5.2', 'harfrust-MIT.txt'],
  ['taffy 0.16.1', 'taffy-MIT.txt'],
  ['seahash 4.1.0', 'seahash-MIT.txt'],
  ['zed-xim-ctext 0.3.0', 'zed-xim-MIT.txt'],
  ['zed-xim-parser 0.3.0', 'zed-xim-MIT.txt'],
]);

// Each document is reproduced once, including notices supplied alongside the
// license. Only public package details appear in the index, never Cargo paths.
export async function viewerNotices(metadata, target, binary = 'QituView') {
  const packages = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
  const dependencies = metadata.resolve.nodes
    .filter(({ id }) => id !== metadata.resolve.root)
    .map(({ id }) => packages.get(id))
    .sort((a, b) => a.name.localeCompare(b.name, 'en') || a.version.localeCompare(b.version, 'en'));
  const documents = new Map();
  const index = [binary + ' · 第三方许可和版权声明 · ' + target, ''];
  async function reference(path) {
    const text = (await readFile(path, 'utf8')).trim();
    if (!text) throw new Error('许可文件为空 ' + path);
    if (!documents.has(text)) documents.set(text, documents.size + 1);
    return '[' + documents.get(text) + ']';
  }
  index.push('Rust standard library · MIT ' + (await reference('rust/RUNTIME-LICENSE')));
  if (target.endsWith('-pc-windows-gnu')) {
    index.push(
      'MinGW-w64 · ZPL-2.1 ' + (await reference('viewer/licenses/mingw-w64.txt')),
      'GCC runtime · GPL-3.0 with GCC Runtime Library Exception ' +
        (await reference('viewer/licenses/GPL-3.0.txt')) +
        (await reference('viewer/licenses/gcc-runtime-exception.txt')),
    );
  }

  for (const pkg of dependencies) {
    // Only skip our own local kernel. Registry packages always need notices.
    if (
      !pkg.source &&
      pkg.name === 'qitu-visual' &&
      resolve(pkg.manifest_path) === resolve('rust/Cargo.toml')
    )
      continue;
    const label = pkg.name + ' ' + pkg.version;
    const dir = dirname(pkg.manifest_path);
    const files = (await readdir(dir, { withFileTypes: true }))
      .filter((file) => file.isFile() && /licen[cs]e|notice|copying|copyright/i.test(file.name))
      .map((file) => file.name)
      .sort();
    const references = [];
    for (const file of files) references.push(await reference(join(dir, file)));
    if (!references.length) {
      let file = pkg.license === 'MIT' && fallback.get(label);
      if (/^(?:MIT OR |MIT\/)?Apache-2\.0$/.test(pkg.license)) file = 'Apache-2.0.txt';
      if (!file) throw new Error('缺少许可正文 ' + label);
      references.push(await reference('viewer/licenses/' + file));
    }
    index.push('', label + ' · ' + pkg.license + ' ' + references.join(''));
    if (pkg.authors?.length) index.push(pkg.authors.join(', '));
  }

  for (const [text, number] of documents) index.push('', '===== [' + number + '] =====', '', text);
  return index.join('\n') + '\n';
}

// Both programs must launch as native Windows GUI applications without a console.
export function checkExecutable(exe, target) {
  const offset = exe.length >= 64 ? exe.readUInt32LE(60) : 0;
  if (
    exe.toString('ascii', 0, 2) !== 'MZ' ||
    offset < 64 ||
    offset + 94 > exe.length ||
    exe.readUInt32LE(offset) !== 0x4550 ||
    exe.readUInt16LE(offset + 4) !== (target.startsWith('aarch64') ? 0xaa64 : 0x8664) ||
    exe.readUInt16LE(offset + 24) !== 0x20b ||
    exe.readUInt16LE(offset + 24 + 68) !== 2
  )
    throw new Error('未生成目标架构的 Windows 图形应用');
}

export async function sourceArchive() {
  return zip(
    await Promise.all(
      (await sources()).map(async (path) => ({
        name: 'Qitu/' + path,
        contents: await readFile(path),
      })),
    ),
  );
}

export function nativeArchive(binary, { exe, readme, license, notices, source }) {
  return zip([
    { name: binary + '/' + binary + '.exe', contents: exe },
    { name: binary + '/README.md', contents: readme },
    { name: binary + '/LICENSE', contents: license },
    { name: binary + '/' + binary + '-THIRD-PARTY.txt', contents: notices },
    { name: binary + '/Qitu-source.zip', contents: source },
  ]);
}

export async function compileViewer({ binary, target, metadata, build }) {
  await syncUI();
  const env = metadata.includes('--offline')
    ? { ...process.env, RUSTUP_AUTO_INSTALL: '0' }
    : process.env;
  const { stdout } = await promisify(execFile)('cargo', metadata, {
    env,
    maxBuffer: 32 * 1024 * 1024,
  });
  const graph = JSON.parse(stdout);
  const notices = Buffer.from(await viewerNotices(graph, target, binary));
  await new Promise((resolve, reject) => {
    const args = [...build, '--config', remapPaths(target, graph.target_directory)];
    const child = spawn('cargo', args, { env, stdio: 'inherit' });
    child.on('error', reject);
    child.on('close', (code) =>
      code === 0 ? resolve() : reject(new Error('Cargo 构建退出码 ' + code)),
    );
  });
  return { notices, targetDirectory: graph.target_directory };
}

async function buildViewer() {
  const options = viewerOptions(process.argv.slice(2));
  const { target, binary } = options;
  const { notices, targetDirectory } = await compileViewer(options);
  const exe = await readFile(join(targetDirectory, target, 'release', binary + '.exe'));
  checkExecutable(exe, target);
  const source = await sourceArchive();
  const readme = await readFile(binary === 'Qitu' ? 'viewer/desktop.md' : 'viewer/README.md');
  const license = await readFile('LICENSE');
  const portable = nativeArchive(binary, { exe, readme, license, notices, source });
  const output = 'dist/' + binary;
  await mkdir('dist', { recursive: true });
  await Promise.all([
    writeFile('dist/Qitu-source.zip', source),
    writeFile('dist/LICENSE', license),
    writeFile(output + '.exe', exe),
    writeFile(output + '-THIRD-PARTY.txt', notices),
    writeFile(output + '-portable.zip', portable),
  ]);
  console.log(
    output + '-portable.zip · ' + target + ' · ' + Math.round(portable.length / 1024) + ' KiB',
  );
}

if (import.meta.main) await buildViewer();
