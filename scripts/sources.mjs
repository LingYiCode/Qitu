// SPDX-License-Identifier: AGPL-3.0-only
import { readdir } from 'node:fs/promises';

// Package the source tree without relying on a Git checkout. Never follow
// symlinks or include personal libraries that sit inside a source directory.
const roots = [
  'AGENTS.md',
  'README.md',
  'LICENSE',
  'package.json',
  'package-lock.json',
  'tsconfig.json',
  'rust/Cargo.lock',
  'rust/RUNTIME-LICENSE',
  'rust/Cargo.toml',
  'viewer/Cargo.lock',
  'viewer/Cargo.toml',
  'viewer/README.md',
  'viewer/desktop.md',
  'viewer/build.rs',
  'viewer/src/manager/art.json',
  'viewer/src/logo.svg',
  'viewer/src/QituView.ico',
  'viewer/src/QituView.rc',
  'viewer/licenses/README.md',
  'viewer/licenses/Apache-2.0.txt',
  'viewer/licenses/GPL-3.0.txt',
  'viewer/licenses/gcc-runtime-exception.txt',
  'viewer/licenses/mingw-w64.txt',
  'viewer/licenses/seahash-MIT.txt',
  'viewer/licenses/taffy-MIT.txt',
  '.prettierrc.json',
  '.editorconfig',
  '.gitattributes',
  '.gitignore',
];

export async function sources() {
  const files = [...roots];
  async function include(dir) {
    let entries;
    try {
      entries = await readdir(dir, { withFileTypes: true });
    } catch (err) {
      if ((dir === 'docs' || dir === 'viewer/tests') && err.code === 'ENOENT') return;
      throw err;
    }
    for (const entry of entries) {
      if (
        entry.name.startsWith('.') ||
        /^(node_modules|dist|target)$/i.test(entry.name) ||
        /\.(?:library|qitu)$/i.test(entry.name)
      )
        continue;
      const path = dir + '/' + entry.name;
      if (entry.isDirectory()) await include(path);
      else if (
        entry.isFile() &&
        (path.startsWith('viewer/')
          ? path.endsWith('.rs')
          : /\.(?:tsx?|m?js|rs|css|svg|html|md)$/i.test(path) ||
            (path.startsWith('docs/') && /\.(?:png|webp|jpe?g)$/i.test(path)))
      )
        files.push(path);
    }
  }
  for (const dir of ['src', 'scripts', 'tests', 'rust/src', 'viewer/src', 'viewer/tests', 'docs'])
    await include(dir);
  return files.sort();
}
