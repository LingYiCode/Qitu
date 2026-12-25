// SPDX-License-Identifier: AGPL-3.0-only
import { Component, useEffect, useRef, useState, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { LoaderCircle } from 'lucide-react';
import { Library } from './storage/library.ts';
import { browserStore, FolderStore, MemoryStore, pickStore } from './storage/store.ts';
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
      try {
        load(await Library.open(await browserStore()));
        if (skip) setError(skip);
      } catch (err) {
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
  useEffect(() => {
    function protectCopy(event: BeforeUnloadEvent) {
      if ((lib && loading) || previous.current?.needsBackup) {
        event.preventDefault();
        event.returnValue = true;
      }
    }
    window.addEventListener('beforeunload', protectCopy);
    return () => window.removeEventListener('beforeunload', protectCopy);
  }, [lib, loading]);

  async function storage(action: StorageAction | 'resume') {
    if (!lib || loading) return;
    setError('');
    if (lib.saving) {
      setError('正在保存更改，请稍后重试。');
      return;
    }
    if (action === 'return' && previous.current) {
      load(previous.current);
      previous.current = null;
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
    setLoading(action === 'demo' ? '正在生成示例素材…' : '正在打开素材库…');
    try {
      if (action === 'demo') {
        const next = await demoLibrary();
        previous.current = lib;
        load(next);
        return;
      }
      if (action === 'resume' && recent) {
        const store = await resume(recent, true);
        if (!store) throw new Error('需要读写授权才能打开上次素材库');
        previous.current?.store.close?.();
        previous.current = null;
        setRecent(undefined);
        load(await Library.open(store));
        return;
      }
      const store = action === 'browser' ? await browserStore() : await pickStore();
      const next = await Library.open(store);
      if (action === 'copy') {
        setLoading('正在复制素材库…');
        await lib.copyTo(next, (n) =>
          setLoading('正在复制 ' + n + ' / ' + lib.catalog.assets.size),
        );
      }
      await remember(store instanceof FolderStore && store.kind === 'disk' ? store : null);
      previous.current?.store.close?.();
      previous.current = null;
      setRecent(undefined);
      load(next);
    } catch (err) {
      if (!(err instanceof Error && err.name === 'AbortError')) setError(messageOf(err));
    } finally {
      setLoading('');
    }
  }
  return (
    <>
      {lib && (
        <Workspace
          key={counter.current}
          lib={lib}
          storage={(action) => void storage(action)}
          recent={recent?.name}
          resume={() => void storage('resume')}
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
