// SPDX-License-Identifier: AGPL-3.0-only
import { mkdtemp, mkdir, readdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { createHash } from 'node:crypto';

export function sample(n, options = {}) {
  const time = 1777777777777 - n;
  return {
    id: createHash('sha256')
      .update('qitu-' + n)
      .digest('hex'),
    name: '坐标 ' + n,
    ext: 'png',
    width: 1200,
    height: 800,
    size: 6000,
    created: time,
    modified: time,
    duration: 0,
    colors: ['#f98427', '#ffd009'],
    fingerprint: 'aaaa5555aaaa5555',
    rating: 0,
    favorite: false,
    tags: [],
    folders: [],
    note: '',
    source: '',
    removed: 0,
    ...options,
  };
}
export function incoming(n, options = {}, path = []) {
  const asset = sample(n, options);
  const original = new Blob(['qitu-' + n]),
    thumbnail = new Blob(['tn-' + n]);
  return { id: asset.id, asset, media: { original, thumbnail }, path };
}
function missing(err) {
  if (err.code === 'ENOENT') throw new DOMException(err.message, 'NotFoundError');
  throw err;
}

// A temporary on-disk implementation of the subset used by FolderStore.
export class TestDirectory {
  constructor(path, name, options = {}) {
    this.path = path;
    this.name = name;
    this.options = options;
  }
  async *keys() {
    yield* await readdir(this.path);
  }
  async getDirectoryHandle(name, { create } = {}) {
    const path = join(this.path, name);
    if (create) await mkdir(path, { recursive: true });
    if (!(await stat(path).catch(missing)).isDirectory()) throw Error('Not a directory');
    return new TestDirectory(path, name, this.options);
  }
  async getFileHandle(name, { create } = {}) {
    const path = join(this.path, name);
    if (create) await writeFile(path, '', { flag: 'a' });
    await stat(path).catch(missing);
    const options = this.options;
    return {
      getFile: async () => new File([await readFile(path).catch(missing)], name),
      createWritable: async () => {
        const chunks = [];
        return {
          async write(data) {
            if (options.failWrite?.(path, chunks.length)) throw Error('Simulated write failure');
            chunks.push(
              typeof data === 'string' ? Buffer.from(data) : Buffer.from(await data.arrayBuffer()),
            );
          },
          async close() {
            if (options.fail?.(path)) throw Error('Simulated write failure');
            await writeFile(path + '.tmp', Buffer.concat(chunks));
            await rename(path + '.tmp', path);
          },
          async abort() {},
        };
      },
    };
  }
  async removeEntry(name) {
    await rm(join(this.path, name)).catch(missing);
  }
}
export async function temporary(t) {
  const path = await mkdtemp(join(tmpdir(), 'qitu-test-'));
  t.after(() => rm(path, { recursive: true, force: true }));
  return new TestDirectory(path, '测试库');
}
