// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import test from 'node:test';
import {
  checkWindowsImports,
  releaseChannel,
  verifyReleaseRef,
} from '../scripts/verify-release.mjs';

test('installer modules load independently of the release verifier', async () => {
  const verifier = new URL('../scripts/verify-release.mjs', import.meta.url).href;
  const hook = registerHooks({
    resolve(specifier, context, next) {
      const result = next(specifier, context);
      assert.notEqual(result.url, verifier, 'installer depends on the release verifier');
      return result;
    },
  });
  try {
    // Bypass the module cache even if the verifier already loaded the installer.
    for (const platform of ['linux', 'macos', 'windows'])
      await import(`../scripts/install/${platform}.mjs?standalone`);
  } finally {
    hook.deregister();
  }
});

test('PE verification checks versioned VC runtime imports, ignoring unrelated text and system DLLs', () => {
  const system = [
    '\tDLL Name: KERNEL32.dll',
    '\tDLL Name: msvcrt.dll',
    '\tDLL Name: msvcp_win.dll',
    '\tDLL Name: api-ms-win-crt-math-l1-1-0.dll',
    '    exported symbol mentioning VCRUNTIME140.dll',
  ].join('\r\n');
  checkWindowsImports(system);
  assert.throws(() => checkWindowsImports('no PE imports'), /导入表/);
  for (const name of [
    'VCRUNTIME140.dll',
    'vcruntime140_1.DLL',
    'MSVCP140_atomic_wait.dll',
    'msvcr120d.dll',
    'concrt140.dll',
  ]) {
    assert.throws(() => checkWindowsImports(system + '\n\tDLL Name: ' + name), /Visual C\+\+/);
  }
});

test('only semantic version tags qualify for a release, with prereleases kept separate', () => {
  for (const tag of ['v0.0.0', 'v1.0.0', 'v20.12.3+build.001', 'v1.2.3+linux-x64'])
    assert.equal(releaseChannel(tag), 'stable', tag);
  for (const tag of ['v1.0.0-rc.1', 'v1.2.3-alpha-2+build.77', 'v0.2.0-0', 'v0.1.2-01x'])
    assert.equal(releaseChannel(tag), 'prerelease', tag);
  for (const tag of [
    'main',
    'vnext',
    'refs/tags/v1.0.0',
    '1.0.0',
    'v1.2',
    'v1.2.3.4',
    'v1.02.3',
    'v2.0.0-01',
    'v1.2.3-',
    'v1.2.3+',
    'v1.2.3-alpha..1',
    'v1.2.3/rc',
    'v1.2.3$(whoami)',
  ])
    assert.equal(releaseChannel(tag), 'none', tag);
});

test('release tags must exactly match the Rust source link and npm version', async () => {
  const versions =
    (viewer, npm = viewer) =>
    async () => ({ viewer, npm });
  assert.equal(await verifyReleaseRef('refs/tags/v0.2.0', versions('0.2.0')), 'stable');
  assert.equal(
    await verifyReleaseRef('refs/tags/v1.0.0-rc.1', versions('1.0.0-rc.1')),
    'prerelease',
  );
  await assert.rejects(verifyReleaseRef('refs/tags/vnext', versions('0.2.0')), /语义版本/);
  await assert.rejects(
    verifyReleaseRef('refs/tags/v0.2.1', versions('0.2.0', '0.2.1')),
    /viewer\/Cargo\.toml/,
  );
  await assert.rejects(
    verifyReleaseRef('refs/tags/v0.2.0', versions('0.2.0', '0.1.9')),
    /package\.json/,
  );
  await assert.rejects(
    verifyReleaseRef('refs/tags/v0.2.0-rc.1', versions('0.2.0')),
    /viewer\/Cargo\.toml/,
  );
});

test('branch, pull request and local checks skip release version lookup', async () => {
  const unexpected = () => assert.fail('unexpected manifest lookup');
  for (const ref of ['refs/heads/main', 'refs/heads/v1.2.3', 'refs/pull/42/merge', undefined])
    assert.equal(await verifyReleaseRef(ref, unexpected), 'none');
});
