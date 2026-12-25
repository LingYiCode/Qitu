// SPDX-License-Identifier: AGPL-3.0-only
// Regenerate only from the 16 original illustrations bundled in this repository.
import { writeFile } from 'node:fs/promises';
import { samples } from '../src/art.ts';

export const demoPath = 'viewer/src/manager/art.json';
export function demoArt() {
  const art = samples.map(([title, folder, tag, draw]) => ({
    title,
    folder,
    tag,
    // Keep subpixel precision and remove platform-specific trig round-off.
    svg: draw().replace(/\d+\.\d{6,}/g, (n) => String(Number(Number(n).toFixed(5)))),
  }));
  return JSON.stringify(art, null, 2) + '\n';
}

if (import.meta.main) await writeFile(demoPath, demoArt());
