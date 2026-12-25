// SPDX-License-Identifier: AGPL-3.0-only
// Explicit developer command. A normal build never contacts a mirror.
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { localEnv, root, run, suffix, target, toolchain } from './rust.mjs';

const sources = [
  'https://rsproxy.cn',
  'https://mirrors.tuna.tsinghua.edu.cn/rustup',
  'https://mirrors.ustc.edu.cn/rust-static',
  'https://static.rust-lang.org',
];
// SHA-256 of the published rustup/archive/1.28.2/<host>/rustup-init[.exe] binaries.
// https://rust-lang.github.io/rustup/installation/other.html
const installers = {
  'linux-x64': [
    'x86_64-unknown-linux-gnu',
    '20a06e644b0d9bd2fbdbfd52d42540bdde820ea7df86e92e533c073da0cdd43c',
  ],
  'linux-arm64': [
    'aarch64-unknown-linux-gnu',
    'e3853c5a252fca15252d07cb23a1bdd9377a8c6f3efa01531109281ae47f841c',
  ],
  'win32-x64': [
    'x86_64-pc-windows-msvc',
    '88d8258dcf6ae4f7a80c7d1088e1f36fa7025a1cfd1343731b4ee6f385121fc0',
  ],
};
async function download(url, limit, timeout) {
  const response = await fetch(url, { signal: AbortSignal.timeout(timeout) });
  if (!response.ok || !response.url.startsWith('https://'))
    throw new Error('HTTP ' + response.status);
  const chunks = [];
  let n = 0;
  for await (const bytes of response.body) {
    n += bytes.length;
    if (n > limit) throw new Error('响应过大');
    chunks.push(bytes);
  }
  return Buffer.concat(chunks);
}
export async function probe(url) {
  try {
    const body = await download(url + '/dist/channel-rust-stable.toml.sha256', 512, 8000);
    if (!/^[0-9a-f]{64}(?:\s|$)/i.test(body.toString())) throw new Error('清单校验文件无效');
    console.log('可访问', url);
    return true;
  } catch (err) {
    console.log('不可用', url, err.cause?.code ?? err.message);
    return false;
  }
}
async function bootstrap(url, env) {
  const bin = join(root, 'cargo', 'bin', 'rustup' + suffix);
  if (existsSync(bin)) return bin;
  try {
    await run('rustup', ['--version'], process.env, true);
    return 'rustup';
  } catch {
    /* Install locally. */
  }
  const pair = installers[process.platform + '-' + process.arch];
  if (!pair) throw new Error('请先通过 rustup.rs 安装 rustup。');
  const [host, sha] = pair;
  const data = await download(
    url + '/rustup/archive/1.28.2/' + host + '/rustup-init' + suffix,
    40 * 1024 * 1024,
    90000,
  );
  if (createHash('sha256').update(data).digest('hex') !== sha)
    throw new Error('rustup 安装文件校验失败');
  await mkdir(root, { recursive: true });
  const dir = await mkdtemp(join(root, 'install-'));
  try {
    const file = join(dir, 'rustup-init' + suffix);
    await writeFile(file, data, { mode: 0o700, flag: 'wx' });
    await run(
      file,
      ['-y', '--profile', 'minimal', '--default-toolchain', 'none', '--no-modify-path'],
      env,
    );
    return bin;
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}
async function main() {
  const check = process.argv.includes('--check');
  if (!check && (await toolchain())) {
    console.log('Rust 和 Wasm 目标已就绪。');
    return;
  }
  const ok = await Promise.all(sources.map(probe));
  if (!ok.some(Boolean)) throw new Error('当前环境无法获取 Rust 清单，未下载安装程序。');
  if (check) return;
  for (const [i, url] of sources.entries()) {
    if (!ok[i]) continue;
    const env = { ...localEnv, RUSTUP_DIST_SERVER: url, RUSTUP_UPDATE_ROOT: url + '/rustup' };
    try {
      const rustup = await bootstrap(url, env);
      await run(
        rustup,
        [
          'toolchain',
          'install',
          'stable',
          '--profile',
          'minimal',
          '--target',
          target,
          '--no-self-update',
        ],
        env,
      );
      if (!(await toolchain())) throw new Error('工具链验证未通过');
      console.log('项目 Rust 工具链已就绪。');
      return;
    } catch (err) {
      console.warn(url, err.message);
    }
  }
  throw new Error('Rust 安装未完成，请检查网络或使用本地工具链。');
}
if (import.meta.main)
  main().catch((err) => {
    console.error(err.message);
    process.exitCode = 1;
  });
