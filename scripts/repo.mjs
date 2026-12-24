// SPDX-License-Identifier: AGPL-3.0-only
import { existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';

const args = process.argv.slice(2);
if (existsSync('.qitu-git/HEAD')) args.unshift('--git-dir=.qitu-git');
const result = spawnSync('git', args, { stdio: 'inherit' });
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
