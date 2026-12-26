// SPDX-License-Identifier: AGPL-3.0-only
import { spawn } from 'node:child_process';
import { constants } from 'node:os';
import { resolve } from 'node:path';

const windows = process.platform === 'win32';
if (!windows && process.platform !== 'linux') {
  console.error('栖图桌面版支持 Windows 和 Linux。');
  process.exitCode = 1;
} else {
  const executable = resolve('dist', windows ? 'Qitu.exe' : 'Qitu');
  const app = spawn(
    executable,
    process.argv.slice(2),
    windows ? { detached: true, stdio: 'ignore' } : { stdio: 'inherit' },
  );
  app.once('error', (error) => {
    const build = windows ? 'npm run build' : 'npm run build:linux';
    console.error(error.code === 'ENOENT' ? `请先运行 ${build}。` : error.message);
    process.exitCode = 1;
  });
  if (windows) {
    app.unref();
  } else {
    app.once('exit', (code, signal) => {
      if (signal) console.error(`栖图因信号 ${signal} 退出。`);
      else if (code !== 0) console.error(`栖图退出码为 ${code}。`);
      process.exitCode = code ?? 128 + constants.signals[signal];
    });
  }
}
