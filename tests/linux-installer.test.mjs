// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import {
  chmod,
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  readlink,
  rm,
  stat,
  symlink,
  writeFile,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';
import { buildLinuxInstaller } from '../scripts/install/linux.mjs';
import { zip } from '../scripts/zip.mjs';

const linux = { skip: process.platform !== 'linux' || process.arch !== 'x64' };
const base = 'Qitu-Linux-x86_64';
const read = (path) => readFile(path, 'utf8');

async function sandbox(t, custom = true) {
  const dir = await mkdtemp(join(tmpdir(), '栖图 安装 % # '));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const home = join(dir, 'home');
  const data = custom ? join(home, '双" 单\\ \' %f $v ` # = ()') : join(home, '.local/share');
  const env = {
    HOME: home,
    TMPDIR: dir,
    PATH: '/usr/bin:/bin',
    ...(custom && { XDG_DATA_HOME: data }),
  };
  const app = join(data, 'qitu-desktop');
  const desktop = join(data, 'applications/io.github.LingYiCode.Qitu.desktop');
  const uninstaller = join(app, 'uninstall.sh');
  const source = join(dir, 'Qitu');
  const archive = join(dir, base + '.tar.gz');
  const installer = join(dir, base + '-Setup.run');
  await mkdir(home);
  await mkdir(source);
  // No GUI or real user profile is involved. Preserve the release's structure
  // with a harmless system executable, a source archive and a license.
  const files = {
    Qitu: await readFile('/bin/true'),
    LICENSE: await readFile('LICENSE'),
    'Qitu-source.zip': zip([{ name: 'Qitu/example', contents: Buffer.from('sample') }]),
    'Qitu-Linux-THIRD-PARTY.txt': 'Notices',
    'Qitu.svg': '<svg/>',
    'Qitu.desktop': '[Desktop Entry]\nExec=Qitu\n',
    'README.md': 'first',
  };
  for (const [name, content] of Object.entries(files)) await writeFile(join(source, name), content);
  await chmod(join(source, 'Qitu'), 0o755);
  function pack() {
    execFileSync('tar', ['--format=ustar', '-czf', base + '.tar.gz', 'Qitu'], { cwd: dir, env });
  }
  pack();
  const build = (version = '0.2.0') => buildLinuxInstaller({ dir, version });
  function run(args = [], { entry = installer, input = '', extra = {}, fail = false } = {}) {
    const out = spawnSync('/bin/sh', [entry, ...args], {
      cwd: home,
      encoding: 'utf8',
      input,
      env: { ...env, ...extra },
      timeout: 10000,
    });
    assert.ifError(out.error);
    assert.notEqual(out.status, null);
    assert.equal(out.status === 0, !fail, out.stderr + out.stdout);
    return out.stdout + out.stderr;
  }
  return {
    dir,
    env,
    data,
    app,
    desktop,
    uninstaller,
    source,
    archive,
    installer,
    pack,
    build,
    run,
  };
}

test(
  'Linux builder wraps the unmodified archive deterministically and rejects invalid releases',
  linux,
  async (t) => {
    const { dir, env, archive, installer, source, pack, build, run } = await sandbox(t);
    const payload = await readFile(archive);
    const cli = resolve('scripts/install/linux.mjs');
    execFileSync(process.execPath, [cli, '--dir', dir, '--version', '0.2.0'], { env });
    const output = await readFile(installer);
    assert.deepEqual(output.subarray(-payload.length), payload);
    assert.deepEqual(await readFile(archive), payload);
    assert.equal((await stat(installer)).mode & 0o777, 0o755);
    assert.equal(await build(), installer);
    assert.deepEqual(await readFile(installer), output);
    assert.match(run(['--verify']), /校验通过/);
    await assert.rejects(buildLinuxInstaller({ dir: 'dist', version: '1.0.0' }), /绝对路径/);
    await assert.rejects(build('1.0.0; echo bad'), /语义版本/);
    await writeFile(join(source, 'Qitu'), 'unexpected');
    pack();
    await assert.rejects(build(), /ELF/);
    await rm(join(source, 'Qitu'));
    pack();
    await assert.rejects(build(), /缺少/);
    await symlink('/bin/true', join(source, 'Qitu'));
    pack();
    await assert.rejects(build(), /意外条目/);
    assert.deepEqual(await readFile(installer), output);
  },
);

test(
  'install, upgrade and both uninstall paths keep personal data and unowned files',
  linux,
  async (t) => {
    const { app, data, desktop, source, uninstaller, build, run, pack } = await sandbox(t);
    const settings = join(data, 'Qitu/settings.json');
    const library = join(data, 'Qitu/Qitu.library');
    await mkdir(library, { recursive: true });
    await writeFile(settings, '{"zoom":256}');
    await writeFile(join(library, 'qitu.json'), 'keep');
    await build();
    assert.match(run(['--console'], { input: 'n\n' }), /取消/);
    assert(!existsSync(app));
    assert(!existsSync(desktop));
    assert.match(run([], { input: 'Y\n' }), /已安装/);
    assert.equal(await readlink(desktop), join(app, 'Qitu.desktop'));
    const menu = await read(desktop);
    assert.match(menu, /^Exec=\/bin\/sh ".*%%f .*\/launch.sh"$/m);
    assert.match(menu, /^Name=卸载栖图$/m);
    assert(menu.includes('\\\\$v'));
    assert(menu.includes('双\\\\"'));
    assert(menu.includes('单\\\\\\\\'));
    assert.equal((await stat(uninstaller)).mode & 0o777, 0o755);
    for (const file of [
      'Qitu',
      'Qitu.svg',
      'Qitu-source.zip',
      'LICENSE',
      'Qitu-Linux-THIRD-PARTY.txt',
    ]) {
      assert.deepEqual(await readFile(join(app, file)), await readFile(join(source, file)));
    }
    const custom = join(app, '自选.library');
    await mkdir(custom);
    await writeFile(join(custom, 'qitu.json'), 'original');
    await writeFile(join(source, 'README.md'), 'second');
    pack();
    await build('0.4.0');
    run(['--yes']);
    assert.equal(await read(join(app, 'VERSION')), '0.4.0\n');
    assert.equal(await read(join(app, 'README.md')), 'second');
    assert.match(run(['--uninstall'], { input: 'n\n' }), /取消/);
    assert(existsSync(join(app, 'Qitu')));
    assert.match(run([], { entry: uninstaller, input: '是\n' }), /已卸载/);
    assert(!existsSync(desktop));
    assert.deepEqual(await readdir(app), ['自选.library']);
    assert.equal(await read(join(custom, 'qitu.json')), 'original');
    assert.equal(await read(settings), '{"zoom":256}');
    assert.equal(await read(join(library, 'qitu.json')), 'keep');
  },
);

test(
  'a portable marker blocks upgrades even after consent and survives uninstall with Data',
  linux,
  async (t) => {
    const { dir, app, desktop, uninstaller, build, run } = await sandbox(t);
    await build();
    run(['--yes']);
    await build('0.4.0');
    const marker = join(app, 'Qitu.portable');
    const settings = join(app, 'Data/settings.json');
    await mkdir(join(app, 'Data'));
    await writeFile(settings, '{"root":"Qitu.library"}');
    await symlink(join(dir, 'missing'), marker);
    assert.match(run(['--yes'], { fail: true }), /便携版标记/);
    assert.equal(await readlink(marker), join(dir, 'missing'));
    await rm(marker);

    // Simulate a portable copy appearing while the upgrade prompt is open.
    const bin = join(dir, 'commands');
    await mkdir(bin);
    await writeFile(
      join(bin, 'zenity'),
      '#!/bin/sh\nif [ "$1" = --question ]; then printf "Qitu portable v1\\n" > "$MARK"; fi\n',
      { mode: 0o755 },
    );
    const extra = { DISPLAY: ':mock', PATH: bin + ':/usr/bin:/bin', MARK: marker };
    assert.match(run([], { extra, fail: true }), /便携版标记/);
    assert.match(run(['--yes'], { fail: true }), /便携版标记/);
    assert.equal(await read(join(app, 'VERSION')), '0.2.0\n');
    assert(existsSync(desktop));
    run(['--yes'], { entry: uninstaller });
    assert(!existsSync(desktop));
    assert.deepEqual((await readdir(app)).sort(), ['Data', 'Qitu.portable']);
    assert.equal(await read(marker), 'Qitu portable v1\n');
    assert.equal(await read(settings), '{"root":"Qitu.library"}');
  },
);

test(
  'modified bundles, foreign destinations, links and changed menu entries stay untouched',
  linux,
  async (t) => {
    const { app, data, desktop, installer, build, run } = await sandbox(t, false);
    await build();
    const original = await readFile(installer);
    await writeFile(installer, original.subarray(0, -1));
    assert.match(run(['--yes'], { fail: true }), /校验失败/);
    assert(!existsSync(app));
    await writeFile(installer, original);
    await mkdir(join(data, 'applications'), { recursive: true });
    await writeFile(desktop, 'not ours');
    run(['--yes'], { fail: true });
    assert.equal(await read(desktop), 'not ours');
    await rm(desktop);
    await symlink(data, app);
    assert.match(run(['--yes'], { fail: true }), /链接/);
    await rm(app);
    await mkdir(app);
    await writeFile(join(app, 'Qitu'), 'another program');
    for (const action of [[], ['--uninstall']]) run([...action, '--yes'], { fail: true });
    assert.equal(await read(join(app, 'Qitu')), 'another program');
    await rm(app, { recursive: true });
    run(['--yes']);
    const file = join(app, 'README.md');
    await writeFile(file, 'edited');
    run(['--uninstall', '--yes'], { fail: true });
    assert.equal(await read(file), 'edited');
    await writeFile(file, 'first');
    await rm(desktop);
    await writeFile(desktop, 'replacement');
    run(['--yes', '--uninstall']);
    assert.equal(await read(desktop), 'replacement');
    assert(!existsSync(app));
    assert.deepEqual(await readdir(data), ['applications']);
  },
);

test(
  'Chinese GUI is preferred, and a failed upgrade rolls back the existing installer',
  linux,
  async (t) => {
    const { dir, app, desktop, source, data, build, run, pack } = await sandbox(t);
    await build();
    const bin = join(dir, 'commands');
    const log = join(dir, 'prompt');
    await mkdir(bin);
    const extra = { DISPLAY: ':mock', PATH: bin + ':/usr/bin:/bin', LOG: log };
    await writeFile(
      join(bin, 'zenity'),
      '#!/bin/sh\nprintf "%s\\n" "$@" >> "$LOG"\nexit "$ANSWER"\n',
      { mode: 0o755 },
    );
    run([], { extra: { ...extra, ANSWER: '1' } });
    assert(!existsSync(app));
    assert.match(await read(log), /--question[\s\S]+--ok-label=安装/);
    run([], { extra: { ...extra, ANSWER: '0' } });
    assert.match(await read(log), /--info[\s\S]+--ok-label=确定/);
    const original = await readFile(join(app, '.qitu-setup-v1'));
    await writeFile(join(source, 'Qitu.svg'), 'new');
    pack();
    await build('0.4.0');
    await writeFile(
      join(bin, 'mv'),
      '#!/bin/sh\ncase "$*" in *"/Qitu/Qitu.svg "*) exit 71;; esac\nexec /bin/mv "$@"\n',
      { mode: 0o755 },
    );
    run(['--yes'], { extra, fail: true });
    assert.deepEqual(await readFile(join(app, '.qitu-setup-v1')), original);
    assert.equal(await read(join(app, 'Qitu.svg')), '<svg/>');
    assert(existsSync(desktop));
    assert.equal(
      (await readdir(data)).some((name) => name.startsWith('.qitu-setup.')),
      false,
    );
    run(['--uninstall', '--yes']);
  },
);
