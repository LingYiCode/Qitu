// SPDX-License-Identifier: AGPL-3.0-only
import { execFileSync } from 'node:child_process';
import { remapPaths } from './build-viewer.mjs';

// Reuse the exact Cargo profile, target and rustflags used by both packagers.
// This avoids a second compilation of the entire GPUI dependency graph in CI.
const manifest = ['--manifest-path', 'viewer/Cargo.toml', '--locked'];
const { target_directory } = JSON.parse(
  execFileSync('cargo', ['metadata', ...manifest, '--no-deps', '--format-version', '1']),
);
const target = process.env.TARGET;
execFileSync(
  'cargo',
  [
    'test',
    ...manifest,
    '--release',
    '--target',
    target,
    '--config',
    remapPaths(target, target_directory),
  ],
  { stdio: 'inherit' },
);
