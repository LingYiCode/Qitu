// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import test from 'node:test';
import { releaseChannel } from '../scripts/verify-release.mjs';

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
