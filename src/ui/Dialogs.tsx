// SPDX-License-Identifier: AGPL-3.0-only
import { useMemo, useState, type FormEvent } from 'react';
import {
  ArrowRight,
  BookOpen,
  CodeXml,
  Copy,
  Database,
  FileText,
  FolderOpen,
  FolderSearch,
  GalleryHorizontalEnd,
  Monitor,
  MousePointer2,
  Play,
  Star,
} from 'lucide-react';
import { descendantIds, formatBytes, type Folder } from '../core/model.ts';
import { Choices, useFolderPath } from './Choices.tsx';
import { visualModule } from '../core/visual.ts';
import { Rename } from './Rename.tsx';
import { Jump } from './Jump.tsx';
import { MarkEditor } from './Marks.tsx';
import { Scan } from './Scan.tsx';
import { Rules } from './Rules.tsx';
import { Logo, Modal } from './common.tsx';
import { messageOf, useDesk, type ModalRequest, type StorageAction } from './desk.ts';

const keyGroups = [
  [
    FolderSearch,
    '查找与导入',
    [
      ['搜索素材', 'Ctrl / ⌘ + K 或 /'],
      ['预览搜索结果 / 选中第一项', 'Enter / ↓'],
      ['快速切换', 'J 或 Ctrl + J'],
      ['导入文件', 'Ctrl / ⌘ + O'],
      ['粘贴图片', 'Ctrl / ⌘ + V'],
      ['显示或隐藏详情', 'I'],
      ['选图后隐藏或恢复两栏', 'Tab'],
    ],
  ],
  [
    MousePointer2,
    '选择与整理',
    [
      ['多选 / 连选', 'Ctrl / ⌘ 或 Shift + 点击'],
      ['框选', '在空白处拖动'],
      ['全选', 'Ctrl / ⌘ + A'],
      ['快速归类', 'Shift + J'],
      ['编辑标签', 'T'],
      ['重命名', 'F2'],
      ['移入回收站 / 恢复', 'Delete'],
    ],
  ],
  [
    GalleryHorizontalEnd,
    '浏览与对比',
    [
      ['切换素材', '↑ ↓ ← →'],
      ['滑过图片速览，松开收起', '按住 Z'],
      ['预览 / 退出预览', '空格 或 Enter'],
      ['全屏浏览 / 返回预览', '预览时按 F5，Esc 返回'],
      ['放大 / 缩小 / 适应', '+  −  0'],
      ['调整缩略图大小', 'Alt + 滚轮'],
      ['双图对比', '选中两张图后按 C'],
      ['并排 / 叠加', '对比时按空格'],
    ],
  ],
  [
    Star,
    '评分与编辑',
    [
      ['收藏 / 取消收藏', 'F'],
      ['评分', '1 – 5，0 清除'],
      ['连续评分', '预览时按 A 开关'],
      ['框选标注 / 添加视频笔记', '预览时按 C'],
      ['撤销编辑', 'Ctrl / ⌘ + Z'],
      ['取消选择 / 退出', 'Esc'],
      ['查看快捷键', '?'],
    ],
  ],
] as const;

function ParentFolder({
  folders,
  editing,
  parent,
  setParent,
}: {
  folders: Folder[];
  editing?: string;
  parent: string;
  setParent: (id: string) => void;
}) {
  const pathFor = useFolderPath(folders);
  const options = useMemo(() => {
    if (!editing) return folders;
    const exclude = descendantIds(folders, editing);
    return folders.filter((f) => !exclude.has(f.id));
  }, [folders, editing]);
  return (
    <Choices items={options} name={(f) => f.name} label="查找上级文件夹" limit={64}>
      {(page) => (
        <label className="dialog-label">
          上级文件夹
          <select value={parent} className="field" onChange={(e) => setParent(e.target.value)}>
            <option value="">素材库根目录</option>
            {parent && !page.some((f) => f.id === parent) && (
              <option value={parent}>{pathFor(parent)}</option>
            )}
            {page.map((f) => (
              <option key={f.id} value={f.id}>
                {pathFor(f.id)}
              </option>
            ))}
          </select>
        </label>
      )}
    </Choices>
  );
}

function EditorDialog({
  request,
  close,
}: {
  request: Extract<ModalRequest, { type: 'text' | 'folder' | 'confirm' }>;
  close: () => void;
}) {
  const { lib, toast } = useDesk();
  const [value, setValue] = useState(
    request.type === 'text'
      ? (request.value ?? '')
      : request.type === 'folder'
        ? (request.folder?.name ?? '')
        : '',
  );
  const [parent, setParent] = useState(
    request.type === 'folder' ? (request.folder?.parent ?? request.parent ?? '') : '',
  );
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  const folders = lib.catalog.folders;
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (saving) return;
    const name = value.trim();
    if (!name && request.type !== 'confirm') {
      setError('请输入名称');
      return;
    }
    setSaving(true);
    try {
      if (request.type === 'folder') {
        if (request.folder) await lib.updateFolder(request.folder.id, name, parent);
        else {
          const folder = await lib.addFolder(name, parent);
          if (request.assign) await lib.assign(request.assign, folder.id);
        }
      } else if (request.type === 'text') await request.submit(name);
      else await request.submit();
      close();
      toast(lib.undoLabel ? '已' + lib.undoLabel : '操作已完成', !!lib.undoLabel);
    } catch (err) {
      setError(messageOf(err));
      setSaving(false);
    }
  }
  const title =
    request.type === 'folder' ? (request.folder ? '编辑文件夹' : '新建文件夹') : request.title;
  return (
    <Modal
      title={title}
      close={() => {
        if (!saving) close();
      }}
    >
      <form onSubmit={submit}>
        {request.type === 'confirm' ? (
          <p className="dialog-message">{request.body}</p>
        ) : (
          <>
            <input
              type="text"
              aria-label={title}
              className="field"
              value={value}
              onChange={(e) => setValue(e.target.value)}
              placeholder={request.type === 'folder' ? '文件夹名称' : request.placeholder}
              maxLength={request.type === 'folder' ? 120 : 240}
              required
            />
            {request.type === 'folder' && (
              <ParentFolder
                folders={folders}
                editing={request.folder?.id}
                parent={parent}
                setParent={setParent}
              />
            )}
            {request.type === 'text' && request.hint && (
              <p className="dialog-hint">{request.hint}</p>
            )}
          </>
        )}
        {error && (
          <p role="alert" className="danger">
            {error}
          </p>
        )}
        <div className="dialog-actions">
          <button type="button" disabled={saving} className="btn" onClick={close}>
            取消
          </button>
          <button
            className={'btn ' + (request.type === 'confirm' ? 'destructive' : 'primary')}
            disabled={saving}
          >
            {saving ? '正在保存…' : request.type === 'confirm' ? request.action : '确定'}
          </button>
        </div>
      </form>
    </Modal>
  );
}

function StorageDialog({ close }: { close: () => void }) {
  const { lib, summary, storage, busy } = useDesk();
  const kind = lib.store.kind;
  const select = (action: StorageAction) => {
    close();
    storage(action);
  };
  return (
    <Modal title="管理素材库" close={close}>
      <div className="current-library">
        <Database size={22} />
        <div>
          <b>{lib.store.name}</b>
          <p>
            {summary.total.toLocaleString()} 项素材 · {formatBytes(summary.size)}（含回收站）
          </p>
        </div>
      </div>
      <p className="dialog-hint">
        {kind === 'disk'
          ? '原图、缩略图和索引都在 Qitu.library 内。移动或备份时请复制整个目录。'
          : kind === 'browser'
            ? '当前素材保存在此浏览器中。清除站点数据可能导致丢失，建议将长期使用的素材复制到本地文件夹。'
            : kind === 'demo'
              ? '示例库仅用于试用。退出时将丢弃本次示例编辑，原素材库不受影响。'
              : '浏览器无法持久保存。关闭本页前，请将素材库复制到本地文件夹。'}
      </p>
      <div className="storage-options">
        {kind === 'demo' && (
          <button onClick={() => select('return')}>
            <ArrowRight />
            <span>
              <b>返回我的素材库</b>
            </span>
          </button>
        )}
        <button disabled={busy} onClick={() => select('disk')}>
          <FolderOpen />
          <span>
            <b>新建或打开本地库</b>
            <small>选择 Qitu.library 或其上级目录。没有素材库时自动新建。</small>
          </span>
        </button>
        {kind !== 'demo' && (
          <button disabled={busy} onClick={() => select('copy')}>
            <Copy />
            <span>
              <b>复制素材库到文件夹</b>
              <small>完整复制到空目录，保留原库并切换到副本。</small>
            </span>
          </button>
        )}
        {kind !== 'browser' && kind !== 'demo' && (
          <button disabled={busy} onClick={() => select('browser')}>
            <Monitor />
            <span>
              <b>打开浏览器素材库</b>
              <small>仅保存在当前浏览器和来源中。</small>
            </span>
          </button>
        )}
        {kind !== 'demo' && (
          <button disabled={busy} onClick={() => select('demo')}>
            <Play />
            <span>
              <b>探索示例库</b>
              <small>用 16 张原创插画体验搜索、整理和预览。</small>
            </span>
          </button>
        )}
      </div>
    </Modal>
  );
}
export function Dialogs({ request }: { request: ModalRequest }) {
  const { show } = useDesk();
  const close = () => show(null);
  switch (request.type) {
    case 'text':
    case 'confirm':
    case 'folder':
      return <EditorDialog request={request} close={close} />;
    case 'rename':
      return <Rename items={request.items} close={close} />;
    case 'jump':
      return <Jump assign={request.assign} close={close} />;
    case 'mark':
      return <MarkEditor request={request} close={close} />;
    case 'scan':
      return <Scan close={close} />;
    case 'rules':
      return <Rules close={close} />;
    case 'library':
      return <StorageDialog close={close} />;
    case 'keys':
      return (
        <Modal title="键盘快捷键" close={close}>
          <div className="key-list">
            {keyGroups.map(([Icon, label, keys]) => (
              <section key={label}>
                <h3>
                  <Icon size={16} />
                  {label}
                </h3>
                {keys.map(([name, key]) => (
                  <div key={name}>
                    <span>{name}</span>
                    <kbd>{key}</kbd>
                  </div>
                ))}
              </section>
            ))}
          </div>
        </Modal>
      );
    case 'errors':
      return (
        <Modal title="未能导入的文件" close={close}>
          <p className="dialog-hint">显示前 5 条错误。已成功导入的素材不受影响。</p>
          {request.messages.map((message, i) => (
            <p key={i} className="dialog-message">
              {message}
            </p>
          ))}
        </Modal>
      );
    case 'about':
      return (
        <Modal title="关于栖图" close={close}>
          <div className="about-brand">
            <Logo size={48} />
            <strong>栖图 Qitu</strong>
            <small>v{__VERSION__}</small>
          </div>
          <p className="dialog-message">本地优先的开源素材管理器。导入、检索和预览均在本机完成。</p>
          <p className="dialog-hint">
            视觉检索引擎 · {visualModule() ? 'Rust / WebAssembly' : 'TypeScript'}
          </p>
          <div className="storage-options">
            <button onClick={() => document.getElementById('download-source')?.click()}>
              <CodeXml />
              <span>
                <b>下载本版本完整源码</b>
                <small>Qitu-source.zip · 包含构建脚本和测试</small>
              </span>
            </button>
            <button onClick={() => document.getElementById('download-license')?.click()}>
              <FileText />
              <span>
                <b>下载许可与第三方声明</b>
                <small>AGPL-3.0-only</small>
              </span>
            </button>
            <button onClick={() => show({ type: 'keys' })}>
              <BookOpen />
              <span>
                <b>快捷键说明</b>
              </span>
            </button>
            <button onClick={() => show({ type: 'library' })}>
              <GalleryHorizontalEnd />
              <span>
                <b>管理素材库</b>
              </span>
            </button>
          </div>
          <p className="dialog-hint">
            © 2026 Qitu contributors. 本软件按 GNU AGPL 第 3
            版发布，允许按许可条款修改和再分发，不提供任何担保。
          </p>
        </Modal>
      );
  }
}
