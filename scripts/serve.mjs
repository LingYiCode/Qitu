// SPDX-License-Identifier: AGPL-3.0-only
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

export function localServer(page) {
  return createServer((req, res) => {
    if (!['GET', 'HEAD'].includes(req.method) || !['/', '/Qitu.html'].includes(req.url)) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, {
      'content-type': 'text/html; charset=utf-8',
      'cache-control': 'no-store',
      'x-frame-options': 'DENY',
      'x-content-type-options': 'nosniff',
      'referrer-policy': 'no-referrer',
    });
    res.end(req.method === 'HEAD' ? undefined : page);
  });
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  const page = await readFile('dist/Qitu.html');
  const port = Number(process.env.PORT || 4173);
  const server = localServer(page);
  server.on('error', (err) => {
    console.error(err.message + '。也可直接用 Chrome 或 Edge 打开 dist/Qitu.html。');
    process.exitCode = 1;
  });
  server.listen(port, '127.0.0.1', () =>
    console.log('栖图运行于 http://127.0.0.1:' + server.address().port),
  );
}
