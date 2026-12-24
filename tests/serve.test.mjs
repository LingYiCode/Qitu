// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { localServer } from '../scripts/serve.mjs';

test('the optional development server only returns the application and its headers', () => {
  const page = Buffer.from('<html>栖图</html>');
  const server = localServer(page);
  function request(method, url) {
    const result = {};
    server.emit(
      'request',
      { method, url },
      {
        writeHead(status, headers) {
          Object.assign(result, { status, headers });
          return this;
        },
        end(body) {
          result.body = body;
        },
      },
    );
    return result;
  }
  for (const path of ['/', '/Qitu.html']) {
    const get = request('GET', path);
    assert.equal(get.status, 200);
    assert.equal(get.body, page);
    assert.equal(get.headers['cache-control'], 'no-store');
    assert.equal(get.headers['content-type'], 'text/html; charset=utf-8');
    const head = request('HEAD', path);
    assert.equal(head.status, 200);
    assert.equal(head.body, undefined);
  }
  for (const path of [
    '/Qitu.library/qitu.json',
    '/README.md',
    '/scripts/build.mjs',
    '/.qitu-git/HEAD',
  ]) {
    assert.equal(request('GET', path).status, 404);
  }
  assert.equal(request('POST', '/').status, 404);
  assert(!server.listening);
});
