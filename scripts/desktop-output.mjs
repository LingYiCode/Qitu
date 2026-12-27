// SPDX-License-Identifier: AGPL-3.0-only
import { copyFile, mkdtemp, readFile, rename, rm } from 'node:fs/promises';
import { join } from 'node:path';

export async function version() {
  return JSON.parse(await readFile('package.json', 'utf8')).version;
}

// Copy from a platform's private build directory into a fresh staging folder.
// Only these named files are downloads. Never include a library or a local profile.
export async function publishDesktop(dir, files) {
  const names = { ...files, LICENSE: 'LICENSE', 'Qitu-source.zip': 'Qitu-source.zip' };
  const stage = await mkdtemp('dist/.package-');
  try {
    for (const [name, source] of Object.entries(names))
      await copyFile(join(dir, source), join(stage, name));
    for (const name of Object.keys(names)) await rename(join(stage, name), join('dist', name));
  } finally {
    await rm(stage, { recursive: true, force: true });
  }
}
