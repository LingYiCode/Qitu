// SPDX-License-Identifier: AGPL-3.0-only
import { execFile, spawn } from 'node:child_process';
import { mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { parseArgs, promisify } from 'node:util';
import { buildWindowsInstaller } from './install/windows.mjs';
import { publishDesktop, version } from './desktop-output.mjs';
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
  // Both the standalone EXE and portable ZIP must work without a VC redist.
  if (target.endsWith('-pc-windows-msvc')) flags.push('-Ctarget-feature=+crt-static');
  return 'target.' + target + '.rustflags=' + JSON.stringify(flags);
}

const fallback = new Map([
  ['harfrust 0.5.2', 'harfrust-MIT.txt'],
  ['taffy 0.16.1', 'taffy-MIT.txt'],
  ['seahash 4.1.0', 'seahash-MIT.txt'],
  ['zed-xim-ctext 0.3.0', 'zed-xim-MIT.txt'],
  ['zed-xim-parser 0.3.0', 'zed-xim-MIT.txt'],
]);

// These declarations sit below the crate root, alongside the code or data
// they cover. Leave test fonts, examples and unrelated build inputs out.
const additionalNotices = new Map([
  ['regex-syntax', ['src/unicode_tables/LICENSE-UNICODE']],
  ['tracing-core', ['src/spin/LICENSE']],
  ['freetype-sys', ['freetype2/docs/FTL.TXT']],
  ['wayland-protocols', ['protocols/COPYING']],
  [
    'wayland-protocols-plasma',
    ['BSD-3-Clause', 'LGPL-2.1-or-later', 'MIT-CMU', 'MIT'].map(
      (id) => 'plasma-wayland-protocols/LICENSES/' + id + '.txt',
    ),
  ],
]);

// Wayland and XCB generate bindings from XML. The protocol authors' notices
// are embedded in those files, separately from the Rust bindings' licenses.
async function protocolNotices(name, dir) {
  if (!/^(?:wayland-client|wayland-protocols(?:-plasma|-wlr)?|xcb)$/.test(name)) return [];
  const files = (await readdir(dir, { recursive: true, withFileTypes: true }))
    .filter((file) => file.isFile() && file.name.endsWith('.xml'))
    .map((file) => relative(dir, join(file.parentPath, file.name)).split(sep).join('/'))
    .sort();
  const notices = [];
  for (const file of files) {
    const xml = await readFile(join(dir, file), 'utf8');
    for (const [, body, comment] of xml.matchAll(
      /<copyright>([\s\S]*?)<\/copyright>|<!--([\s\S]*?)-->/g,
    )) {
      if (!body && !/copyright/i.test(comment)) continue;
      notices.push([
        file,
        (body || comment)
          .trim()
          .replace(/^<!\[CDATA\[|\]\]>$/g, '')
          .trim(),
      ]);
    }
  }
  return notices;
}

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
  function document(text, label) {
    if (!text) throw new Error('许可文件为空 ' + label);
    if (!documents.has(text)) documents.set(text, documents.size + 1);
    return '[' + documents.get(text) + ']';
  }
  async function reference(path) {
    return document((await readFile(path, 'utf8')).trim(), path);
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
      if (pkg.repository === 'https://github.com/madsmtm/objc2') {
        if (pkg.license === 'MIT') file = 'objc2-MIT.txt';
        if (pkg.license === 'Zlib OR Apache-2.0 OR MIT') file = 'Apache-2.0.txt';
      }
      if (!file) throw new Error('缺少许可正文 ' + label);
      references.push(await reference('viewer/licenses/' + file));
    }
    index.push('', label + ' · ' + pkg.license + ' ' + references.join(''));
    if (pkg.authors?.length) index.push(pkg.authors.join(', '));
    if (pkg.source === 'registry+https://github.com/rust-lang/crates.io-index') {
      index.push(`源码 https://crates.io/api/v1/crates/${pkg.name}/${pkg.version}/download`);
    }
    for (const file of additionalNotices.get(pkg.name) ?? [])
      index.push(file + ' ' + (await reference(join(dir, file))));
    for (const [file, text] of await protocolNotices(pkg.name, dir))
      index.push(file + ' ' + document(text, file));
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
    // Only a fresh portable manager opts into local Data storage. Never copy
    // an existing marker, settings or a library from the output directory.
    ...(binary === 'Qitu'
      ? [{ name: 'Qitu/Qitu.portable', contents: Buffer.from('Qitu portable v1\n', 'ascii') }]
      : []),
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
  // Keep the developer executable out of the download directory. The public
  // Qitu.exe URL now delivers a wizard. The manager is also in the portable ZIP.
  const dir = binary === 'Qitu' ? resolve('dist/.build/windows') : 'dist';
  const output = join(dir, binary);
  await mkdir(dir, { recursive: true });
  await Promise.all([
    writeFile(join(dir, 'Qitu-source.zip'), source),
    writeFile(join(dir, 'LICENSE'), license),
    writeFile(output + '.exe', exe),
    writeFile(output + '-THIRD-PARTY.txt', notices),
    writeFile(output + '-portable.zip', portable),
  ]);
  if (binary === 'Qitu') {
    await buildWindowsInstaller({
      dir,
      version: await version(),
      arm64: target.startsWith('aarch64'),
    });
    await publishDesktop(dir, {
      'Qitu.exe': 'Qitu-Setup.exe',
      'Qitu-portable.zip': 'Qitu-portable.zip',
      'Qitu-THIRD-PARTY.txt': 'Qitu-THIRD-PARTY.txt',
    });
    console.log('dist/Qitu.exe · Windows 当前用户安装向导');
  }
  console.log(
    'dist/' +
      binary +
      '-portable.zip · ' +
      target +
      ' · ' +
      Math.round(portable.length / 1024) +
      ' KiB',
  );
}

if (import.meta.main) await buildViewer();
