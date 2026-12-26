// SPDX-License-Identifier: AGPL-3.0-only
import { spawn } from 'node:child_process';
import { resolve } from 'node:path';

if (process.platform !== 'win32') {
  console.error('请在 Windows 上运行 dist/Qitu.exe。');
  process.exitCode = 1;
} else {
  const app = spawn(resolve('dist/Qitu.exe'), process.argv.slice(2), {
    detached: true,
    stdio: 'ignore',
  });
  app.on('error', (error) => {
    console.error(error.code === 'ENOENT' ? '请先运行 npm run build。' : error.message);
    process.exitCode = 1;
  });
  app.unref();
}
