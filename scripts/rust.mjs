// SPDX-License-Identifier: AGPL-3.0-only
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';

export const target = 'wasm32-unknown-unknown';
export const suffix = process.platform === 'win32' ? '.exe' : '';
export const root = resolve('.qitu-rust', process.platform + '-' + process.arch);
// rustc and cargo may both be rustup proxies. Probing an absent toolchain
// must not trigger its download, even when a system override is active.
const offlineEnv = {
  ...process.env,
  RUSTUP_AUTO_INSTALL: '0',
  RUSTUP_NO_UPDATE_CHECK: '1',
  CARGO_NET_OFFLINE: 'true',
};
export const localEnv = {
  ...offlineEnv,
  CARGO_HOME: join(root, 'cargo'),
  RUSTUP_HOME: join(root, 'rustup'),
  RUSTUP_TOOLCHAIN: 'stable',
  PATH: join(root, 'cargo', 'bin') + delimiter + process.env.PATH,
};
const output = resolve('rust', 'target');
const manifest = ['--locked', '--offline', '--manifest-path', 'rust/Cargo.toml'];

export function run(command, args, env = process.env, capture = false) {
  return new Promise((res, rej) => {
    const child = spawn(command, args, {
      env,
      stdio: ['ignore', capture ? 'pipe' : 'inherit', 'inherit'],
    });
    let value = '';
    child.stdout?.on('data', (chunk) => (value += chunk));
    child.on('error', rej);
    child.on('close', (code) =>
      code === 0 ? res(value.trim()) : rej(new Error(command + ' 退出码 ' + code)),
    );
  });
}
export async function toolchain() {
  const candidates = [offlineEnv];
  if (existsSync(join(root, 'rustup', 'toolchains'))) candidates.unshift(localEnv);
  for (const env of candidates) {
    try {
      const dir = await run('rustc', ['--print', 'target-libdir', '--target', target], env, true);
      if (!(await readdir(dir)).some((f) => /^libstd-.*\.rlib$/.test(f))) continue;
      await run('cargo', ['--version'], env, true);
      return env;
    } catch (err) {
      if (err.code && err.code !== 'ENOENT' && err.code !== 'EACCES') throw err;
    }
  }
}
export async function buildRust(required = false) {
  const env = await toolchain();
  if (!env) {
    const problem = '未找到 Cargo 和 Rust 的 ' + target + ' 目标。可运行 npm run setup:rust。';
    if (required) throw new Error(problem);
    console.log(problem + '本次使用 TypeScript 检索。');
    return;
  }
  // wasm-ld treats '%' in its temporary output path as a placeholder.
  const temp = output.includes('%') ? await mkdtemp(join(tmpdir(), 'qitu-wasm-')) : undefined;
  const dir = temp ?? output;
  try {
    await run(
      'cargo',
      ['build', ...manifest, '--target-dir', dir, '--release', '--target', target],
      env,
    );
    const bytes = await readFile(join(dir, target, 'release', 'qitu_visual.wasm'));
    if (!WebAssembly.validate(bytes)) throw new Error('Rust 构建未生成有效的 Wasm');
    console.log('Rust 视觉检索 · ' + bytes.length + ' 字节');
    return bytes;
  } finally {
    if (temp) await rm(temp, { recursive: true, force: true });
  }
}
