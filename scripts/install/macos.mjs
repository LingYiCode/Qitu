// SPDX-License-Identifier: AGPL-3.0-only
import { execFileSync } from 'node:child_process';
import { chmod, copyFile, mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { releaseChannel } from '../release-channel.mjs';

const identifier = 'io.github.LingYiCode.Qitu';
const minimum = '13.0';
export const macPackage = 'Qitu-macOS-Universal.pkg';
export const macNotices = 'Qitu-macOS-THIRD-PARTY.txt';

export function distribution(version) {
  if (releaseChannel('v' + version) === 'none') throw new Error('无效版本');
  // The product has exactly one domain. No customLocation, privileged scripts
  // or relocation search that could target another copy in /Applications.
  return `<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
  <title>栖图 Qitu ${version}</title>
  <domains enable_anywhere="false" enable_localSystem="false" enable_currentUserHome="true"/>
  <options customize="never" require-scripts="false" hostArchitectures="arm64,x86_64"/>
  <volume-check><allowed-os-versions><os-version min="${minimum}"/></allowed-os-versions></volume-check>
  <welcome file="Welcome.html" mime-type="text/html"/>
  <license file="License.txt" mime-type="text/plain"/>
  <conclusion file="Finish.html" mime-type="text/html"/>
  <choices-outline><line choice="qitu"/></choices-outline>
  <choice id="qitu" visible="false"><pkg-ref id="${identifier}"/></choice>
  <pkg-ref id="${identifier}" version="${version}" onConclusion="none">Qitu.pkg</pkg-ref>
</installer-gui-script>
`;
}

// The repository icon already contains PNGs. Keep those exact pixels for
// Finder and the Dock, including the high-density 16, 32 and 128 point sizes.
export function macIcon(ico) {
  if (ico.length < 6 || ico.readUInt32LE(0) !== 0x10000) throw new Error('图标格式无效');
  const images = new Map();
  for (let i = 0; i < ico.readUInt16LE(4); i++) {
    const offset = 6 + 16 * i;
    const size = ico.readUInt32LE(offset + 8);
    const start = ico.readUInt32LE(offset + 12);
    const width = ico[offset] || 256;
    const png = ico.subarray(start, start + size);
    if (
      png.length !== size ||
      png.readUInt32BE(0) !== 0x89504e47 ||
      png.readUInt32BE(16) !== width ||
      png.readUInt32BE(20) !== width
    )
      throw new Error('图标帧无效');
    images.set(width, png);
  }
  function chunk(id, bytes) {
    if (!bytes) throw new Error('缺少图标帧 ' + id);
    const header = Buffer.alloc(8);
    header.write(id, 'ascii');
    header.writeUInt32BE(bytes.length + 8, 4);
    return Buffer.concat([header, bytes]);
  }
  const sizes = {
    icp4: 16,
    icp5: 32,
    icp6: 64,
    ic07: 128,
    ic08: 256,
    ic11: 32,
    ic12: 64,
    ic13: 256,
  };
  return chunk(
    'icns',
    Buffer.concat(Object.entries(sizes).map(([id, width]) => chunk(id, images.get(width)))),
  );
}

function plist(path, value) {
  execFileSync('plutil', ['-convert', 'xml1', '-o', path, '-'], { input: JSON.stringify(value) });
}

export async function buildMacInstaller({ dir, version, executables }) {
  const xml = distribution(version);
  const output = resolve(dir);
  await mkdir(output, { recursive: true });
  const work = await mkdtemp(join(output, '.macos-'));
  const root = join(work, 'root');
  const app = join(root, 'Qitu.app');
  const contents = join(app, 'Contents');
  const resources = join(contents, 'Resources');
  const exe = join(contents, 'MacOS/Qitu');
  const run = (command, args) => execFileSync(command, args, { cwd: work, stdio: 'inherit' });
  try {
    await mkdir(resources, { recursive: true });
    await mkdir(join(contents, 'MacOS'));
    run('lipo', ['-create', ...executables, '-output', exe]);
    await chmod(exe, 0o755);
    run('lipo', [exe, '-verify_arch', 'arm64', 'x86_64']);
    plist(join(contents, 'Info.plist'), {
      CFBundleName: 'Qitu',
      CFBundleDisplayName: '栖图 Qitu',
      CFBundleIdentifier: identifier,
      CFBundlePackageType: 'APPL',
      CFBundleExecutable: 'Qitu',
      CFBundleIconFile: 'Qitu.icns',
      CFBundleDevelopmentRegion: 'zh_CN',
      CFBundleInfoDictionaryVersion: '6.0',
      CFBundleShortVersionString: version,
      CFBundleVersion: version.split(/[+-]/, 1)[0],
      NSHighResolutionCapable: true,
      LSMinimumSystemVersion: minimum,
    });
    await writeFile(
      join(resources, 'Qitu.icns'),
      macIcon(await readFile('viewer/src/QituView.ico')),
    );
    for (const name of ['Qitu-source.zip', macNotices, 'LICENSE'])
      await copyFile(join(output, name), join(resources, name));
    await copyFile('viewer/desktop.md', join(resources, 'README.md'));
    // A universal arm64 program needs a code signature. Ad hoc signing checks
    // local integrity and does not imply Developer ID or Apple notarization.
    run('codesign', ['--force', '--sign', '-', '--timestamp=none', app]);
    run('codesign', ['--verify', '--strict', '--all-architectures', app]);

    plist(join(work, 'Components.plist'), [
      {
        RootRelativeBundlePath: 'Qitu.app',
        BundleHasStrictIdentifier: true,
        BundleIsRelocatable: false,
        BundleIsVersionChecked: true,
        BundleOverwriteAction: 'upgrade',
      },
    ]);
    run('pkgbuild', [
      '--root',
      root,
      '--component-plist',
      'Components.plist',
      '--identifier',
      identifier,
      '--version',
      version,
      '--install-location',
      '/Applications',
      'Qitu.pkg',
    ]);
    const pages = join(work, 'pages');
    await mkdir(pages);
    await copyFile(join(output, 'LICENSE'), join(pages, 'License.txt'));
    const page = (file, heading, text) =>
      writeFile(
        join(pages, file),
        '<!doctype html><html lang="zh-CN"><meta charset="utf-8"><style>body{font:14px -apple-system,sans-serif;line-height:1.6}h1{font-size:20px}</style><h1>' +
          heading +
          '</h1>' +
          text +
          '</html>',
      );
    await page(
      'Welcome.html',
      '欢迎安装栖图 ' + version,
      '<p>栖图是一款本地图片素材管理器。</p><p>仅安装到你的个人应用程序文件夹 <b>~/Applications/Qitu.app</b>，无需管理员权限。</p><p>升级前请退出栖图。素材库与偏好设置保留在原处。</p>',
    );
    await page(
      'Finish.html',
      '栖图已安装',
      '<p>在访达中按 ⇧⌘G，输入 <b>~/Applications</b> 并打开 Qitu。</p><p>换电脑后，选「打开已有库」并选择完整的 .library 文件夹。</p><p>卸载时退出栖图，将个人应用程序文件夹中的 Qitu 移入废纸篓。素材库与偏好设置不会随之移除。</p>',
    );
    await writeFile(join(work, 'Distribution.xml'), xml);
    run('productbuild', [
      '--distribution',
      'Distribution.xml',
      '--resources',
      pages,
      '--package-path',
      work,
      macPackage,
    ]);
    await mkdir(join(output, '.build/macos'), { recursive: true });
    await copyFile(exe, join(output, '.build/macos/Qitu'));
    await rename(join(work, macPackage), join(output, macPackage));
  } finally {
    await rm(work, { recursive: true, force: true });
  }
}
