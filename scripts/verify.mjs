// SPDX-License-Identifier: AGPL-3.0-only
import { readFile } from 'node:fs/promises';
import { crc32, inflateRawSync } from 'node:zlib';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';
import { Script } from 'node:vm';
import { sources } from './sources.mjs';
import { zip } from './zip.mjs';

function readArchive(data) {
  let offset = 0;
  const entries = [];
  while (data.readUInt32LE(offset) === 0x04034b50) {
    assert.equal(data.readUInt16LE(offset + 8), 8);
    const expected = data.readUInt32LE(offset + 14);
    const size = data.readUInt32LE(offset + 18);
    const length = data.readUInt16LE(offset + 26);
    const name = data.subarray(offset + 30, offset + 30 + length).toString();
    assert.match(name, /^Qitu\/[\p{L}\p{M}\p{N} _./#%()-]+$/u);
    assert(!name.split('/').includes('..'));
    assert(
      !/node_modules|\.git\/|\.qitu-|rust\/target|\.qitu-git|\.library|\.env\b|\.aws\b|\/dist\//i.test(
        name,
      ),
    );
    offset += 30 + length;
    const contents = inflateRawSync(data.subarray(offset, offset + size));
    assert.equal(crc32(contents), expected);
    entries.push({ name, contents });
    offset += size;
  }
  assert.equal(data.readUInt32LE(offset), 0x02014b50);
  assert.deepEqual(zip(entries), data);
  return entries;
}

const html = await readFile('dist/Qitu.html', 'utf8');
const js = html.match(/<script>([\s\S]+?)<\/script>/)?.[1];
assert(js);
new Script(js);
const hash = createHash('sha256').update(js).digest('base64');
const rust = html.includes('name="qitu-engine" content="rust-wasm"');
if (process.env.QITU_REQUIRE_RUST === '1') assert(rust, '完整验收需要内嵌 Rust Wasm');
assert(
  html.includes("script-src 'sha256-" + hash + "'" + (rust ? " 'wasm-unsafe-eval'" : '') + ';'),
);
assert(!html.includes("'unsafe-eval'"));
if (rust) {
  const wasm = js.match(/["'](AGFzbQE[A-Za-z0-9+\/=]+)["']/)?.[1];
  assert(wasm, 'Missing Rust module');
  const mod = new WebAssembly.Module(Buffer.from(wasm, 'base64'));
  assert.equal(WebAssembly.Module.imports(mod).length, 0);
  const instance = new WebAssembly.Instance(mod);
  assert.equal(typeof instance.exports.rank, 'function');
  assert.equal(typeof instance.exports.allocate_scan, 'function');
  assert.equal(typeof instance.exports.scan_groups, 'function');
}
assert(html.includes("default-src 'none'"));
assert.doesNotMatch(html, /<(?:script|img|link)\b[^>]*(?:src|href)="https?:/i);
assert.doesNotMatch(html, /@@[A-Z]+@@/);
const source = await readFile('dist/Qitu-source.zip');
const encoded = html.match(/href="data:application\/zip;base64,([^"]+)"/)?.[1];
assert(encoded);
assert.deepEqual(Buffer.from(encoded, 'base64'), source);
const files = readArchive(source);
assert.deepEqual(
  files.map(({ name }) => name),
  (await sources()).map((path) => 'Qitu/' + path),
);
for (const { name, contents } of files) assert.deepEqual(contents, await readFile(name.slice(5)));
for (const path of [
  'LICENSE',
  'README.md',
  'AGENTS.md',
  'scripts/build.mjs',
  'scripts/sources.mjs',
  'scripts/verify-all.mjs',
  'scripts/test-rust.mjs',
  'scripts/rust.mjs',
  'rust/Cargo.lock',
  'rust/Cargo.toml',
  'rust/src/lib.rs',
  'rust/src/wasm.rs',
  'rust/src/scan.rs',
  'src/core/scan.ts',
  'src/scan-worker.ts',
  'src/core/visual.ts',
  'package-lock.json',
  'src/main.tsx',
  'src/storage/indexed.ts',
  'src/order-worker.ts',
  'src/index.html',
  'tests/browser.mjs',
  'tests/scan-browser.mjs',
  'tests/persistence-browser.mjs',
]) {
  assert(
    files.some((file) => file.name === 'Qitu/' + path),
    path,
  );
}
const license = await readFile('LICENSE', 'utf8');
assert(license.startsWith('GNU AFFERO GENERAL PUBLIC LICENSE'));
const encodedLicense = html.match(/href="data:text\/plain;charset=utf-8;base64,([^"]+)"/)?.[1];
assert(encodedLicense);
assert.equal(
  Buffer.from(encodedLicense, 'base64').toString(),
  license + '\n\n' + (await readFile('dist/THIRD-PARTY.txt', 'utf8')),
);
await assert.rejects(readFile('dist/Qitu.cmd'), { code: 'ENOENT' });
const portable = readArchive(await readFile('dist/Qitu-web.zip'));
assert.deepEqual(
  portable.map((file) => file.name),
  ['Qitu/Qitu.html', 'Qitu/LICENSE', 'Qitu/THIRD-PARTY.txt', 'Qitu/Qitu-source.zip'],
);
for (const { name, contents } of portable)
  assert.deepEqual(contents, await readFile('dist/' + name.slice(5)));
console.log('离线包校验通过 · ' + files.length + ' 个源码文件 · 脚本、许可证、源码及便携包一致');
