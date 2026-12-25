// SPDX-License-Identifier: AGPL-3.0-only
import { access } from 'node:fs/promises';
import { run, toolchain } from './rust.mjs';

if (!(await toolchain()))
  throw new Error('完整验收需要 Rust 和 Wasm，请先运行 npm run setup:rust。');

// browser.mjs already runs the scan review flow. Require every entry point
// before building so an incomplete checkout cannot silently skip a suite.
const suites = [
  'tests/browser.mjs',
  'tests/persistence-browser.mjs',
  'tests/controls-browser.mjs',
  'tests/motion-browser.mjs',
  'tests/polish-browser.mjs',
  'tests/sidebar-browser.mjs',
  'tests/peek-browser.mjs',
  'tests/media-browser.mjs',
  'tests/presentation-browser.mjs',
];
for (const file of suites) await access(file);

// The flag also reaches the build and archive validation inside npm run verify.
// All browser suites exercise the same strictly built, verified artifact.
const env = { ...process.env, QITU_REQUIRE_RUST: '1' };
await run(process.execPath, [process.env.npm_execpath, 'run', 'verify'], env);
await run(process.execPath, ['scripts/test-rust.mjs'], env);
for (const file of suites) await run(process.execPath, [file], env);
