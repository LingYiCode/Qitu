// SPDX-License-Identifier: AGPL-3.0-only
import { Component, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { LoaderCircle } from 'lucide-react';
import { Library } from './storage/library.ts';
import { browserStore, FolderStore, MemoryStore, pickStore, type Store } from './storage/store.ts';
import { recall, remember, resume, type Recent } from './storage/recent.ts';
import { demoLibrary } from './demo.ts';
import { Workspace } from './ui/Workspace.tsx';
import { messageOf, type StorageAction } from './ui/desk.ts';
import { Logo } from './ui/common.tsx';
import './style.css';

function App() {
  const [lib, setLib] = useState<Library>();
  const [recent, setRecent] = useState<Recent>();
  const [error, setError] = useState('');
  const [loading, setLoading] = useState('正在打开素材库…');
  const pending = Boolean(loading);
  const switching = useRef(false);
  const previous = useRef<Library | null>(null);
  const counter = useRef(0);
  function load(next: Library) {
    if (lib && lib !== previous.current && lib !== next) lib.store.close?.();
    counter.current++;
    setLib(next);
    setError('');
    setLoading('');
  }
  useEffect(() => {
    async function open() {
      const last = await recall();
      let skip = '';
      if (last) {
        try {
          const stored = await resume(last, false);
          if (stored) {
            load(await Library.open(stored));
            return;
          }
          setRecent(last);
        } catch {
          skip = '未能打开上次的素材库，请重新选择文件夹。';
        }
      }
      let browser: Store | undefined;
      try {
        browser = await browserStore();
        load(await Library.open(browser));
        if (skip) setError(skip);
      } catch (err) {
        browser?.close?.();
        load(new Library(new MemoryStore()));
        const reason =
          err instanceof DOMException || err instanceof TypeError
            ? '浏览器存储不可用'
            : messageOf(err);
        setError(
          skip +
            '无法打开浏览器素材库。' +
            reason +
            '。当前仅临时保存，请使用「管理素材库」选择本地文件夹。',
        );
      }
    }
    void open();
  }, []);
  useLayoutEffect(() => {
    // A picker can yield before React has made the old workspace inert. Global
    // shortcuts and file drops on the progress screen also bypass that subtree.
    const blocked = () => switching.current || pending;
    function blockInput(event: Event) {
      if (!blocked()) return;
      event.stopImmediatePropagation();
      if (event instanceof KeyboardEvent) {
        // Keep browser and assistive shortcuts available, except Open File.
        if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'o')
          event.preventDefault();
      } else {
        event.preventDefault();
        if (event.target instanceof HTMLInputElement && event.target.type === 'file')
          event.target.value = '';
      }
    }
    function protectCopy(event: BeforeUnloadEvent) {
      if ((lib && blocked()) || previous.current?.needsBackup) {
        event.preventDefault();
        event.returnValue = true;
      }
    }
    const controller = new AbortController();
    const { signal } = controller;
    for (const type of [
      'keydown',
      'paste',
      'click',
      'input',
      'change',
      'dragenter',
      'dragover',
      'drop',
    ])
      window.addEventListener(type, blockInput, { capture: true, signal });
    window.addEventListener('beforeunload', protectCopy, { signal });
    return () => controller.abort();
  }, [lib, pending]);

  async function storage(action: StorageAction | 'resume') {
    if (!lib || pending || switching.current) return;
    setError('');
    if (lib.saving) {
      setError('正在保存更改，请稍后重试。');
      return;
    }
    if (action === 'return') {
      if (previous.current) {
        load(previous.current);
        previous.current = null;
      }
      return;
    }
    if (previous.current?.needsBackup) {
      setError('请先返回临时库，将它复制到本地文件夹后再切换。');
      return;
    }
    if (lib.needsBackup && action !== 'copy' && action !== 'demo') {
      setError('临时库有未保存的内容。请使用「管理素材库 → 复制素材库到文件夹」。');
      return;
    }
    switching.current = true;
    let destination: Store | undefined;
    const revision = lib.snapshot();
    const checkSource = () => {
      if (lib.saving || lib.snapshot() !== revision)
        throw new Error('切换期间素材库有更改，已保留当前素材库。请检查后重试。');
    };
    setLoading(action === 'demo' ? '正在生成示例素材…' : '正在打开素材库…');
    try {
      if (action === 'demo') {
        const next = await demoLibrary();
        checkSource();
        previous.current = lib;
        load(next);
        return;
      }
      if (action === 'resume') {
        const store = recent && (await resume(recent, true));
        if (!store) throw new Error('需要读写授权才能打开上次素材库');
        destination = store;
      } else destination = action === 'browser' ? await browserStore() : await pickStore();
      const next = await Library.open(destination);
      if (action === 'copy') {
        checkSource();
        setLoading('正在复制素材库…');
        await lib.copyTo(next, (n) =>
          setLoading('正在复制 ' + n + ' / ' + lib.catalog.assets.size),
        );
      }
      checkSource();
      if (action !== 'resume') {
        await remember(
          destination instanceof FolderStore && destination.kind === 'disk' ? destination : null,
        );
        checkSource();
      }
      previous.current?.store.close?.();
      previous.current = null;
      setRecent(undefined);
      load(next);
    } catch (err) {
      destination?.close?.();
      if (!(err instanceof Error && err.name === 'AbortError')) setError(messageOf(err));
    } finally {
      switching.current = false;
      setLoading('');
    }
  }
  return (
    <>
      {lib && (
        <Workspace
          key={counter.current}
          lib={lib}
          switching={pending}
          storage={(action) => void storage(action)}
          recent={recent?.name}
          dismissRecent={() => {
            setRecent(undefined);
            void remember(null);
          }}
        />
      )}
      {error && (
        <div className="global-error" role="alert">
          <span>{error}</span>
          <button onClick={() => setError('')}>知道了</button>
        </div>
      )}
      {loading && (
        <div className="loading" role="status">
          <Logo size={46} />
          <p>
            <LoaderCircle className="spinning" size={15} />
            {loading}
          </p>
        </div>
      )}
    </>
  );
}
class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  render() {
    return this.state.failed ? (
      <main className="loading">
        <Logo size={48} />
        <h1>界面加载失败</h1>
        <p>请使用桌面版 Chrome 或 Edge 重新打开栖图。</p>
        <button className="btn" onClick={() => location.reload()}>
          重新加载
        </button>
      </main>
    ) : (
      this.props.children
    );
  }
}

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>
    <App />
  </ErrorBoundary>,
);
