// SPDX-License-Identifier: AGPL-3.0-only
import { run, toolchain } from './rust.mjs';

const env = await toolchain();
if (!env) throw new Error('请先运行 npm run setup:rust。');
await run('cargo', ['test', '--locked', '--offline', '--manifest-path', 'rust/Cargo.toml'], env);
await run(process.execPath, ['--test', 'tests/visual.test.mjs'], {
  ...env,
  QITU_REQUIRE_RUST: '1',
});
