// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useMemo, useRef, useState } from 'react';
import { ArrowRight, ChevronLeft, ChevronRight } from 'lucide-react';
import type { Asset } from '../core/model.ts';
import { renamePlan, renameOne, type RenamePlan, type RenameSpec } from '../core/rename.ts';
import { IconButton, Modal } from './common.tsx';
import { messageOf, useDesk } from './desk.ts';

const tokens = [
  ['序号', '%NNN'],
  ['原名称', '*'],
  ['添加日期', '%D'],
  ['标签', '%T'],
];
const pageSize = 6;
export function Rename({ items, close }: { items: Asset[]; close: () => void }) {
  const { lib, toast } = useDesk();
  const [mode, setMode] = useState<'format' | 'replace'>('format');
  const [pattern, setPattern] = useState('*-%NNN');
  const [start, setStart] = useState('1');
  const [find, setFind] = useState('');
  const [replacement, setReplacement] = useState('');
  const [page, setPage] = useState(0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [plan, setPlan] = useState<{ spec: RenameSpec; data: RenamePlan }>();
  const field = useRef<HTMLInputElement>(null);
  const spec = useMemo<RenameSpec>(
    () =>
      mode === 'format'
        ? { mode, pattern, start: start === '' ? NaN : Number(start) }
        : { mode, find, replacement },
    [mode, pattern, start, find, replacement],
  );
  useEffect(() => {
    const controller = new AbortController();
    setError('');
    renamePlan(items, spec, controller.signal)
      .then((data) => {
        if (!controller.signal.aborted) setPlan({ spec, data });
      })
      .catch((err) => {
        if (!controller.signal.aborted) setError(messageOf(err));
      });
    return () => controller.abort();
  }, [spec, items]);
  const info = plan?.spec === spec ? plan.data : undefined;
  const ready = info && !info.error && info.changes.size > 0 && !saving;
  async function save() {
    if (!ready) return;
    setSaving(true);
    try {
      await lib.renameMany(info.changes);
      close();
      toast('已重命名 ' + info.changes.size + ' 项素材', true);
    } catch (err) {
      setError(messageOf(err));
      setSaving(false);
    }
  }
  function insert(token: string) {
    const node = field.current!;
    const from = node.selectionStart ?? pattern.length;
    const to = node.selectionEnd ?? pattern.length;
    setPattern(pattern.slice(0, from) + token + pattern.slice(to));
    requestAnimationFrame(() => {
      node.focus();
      node.setSelectionRange(from + token.length, from + token.length);
    });
  }
  return (
    <Modal
      title={'批量重命名 · ' + items.length + ' 项'}
      close={() => {
        if (!saving) close();
      }}
    >
      <form
        className="rename-form"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div className="segmented">
          <button
            type="button"
            className={mode === 'format' ? 'active' : ''}
            onClick={() => setMode('format')}
          >
            格式命名
          </button>
          <button
            type="button"
            className={mode === 'replace' ? 'active' : ''}
            onClick={() => setMode('replace')}
          >
            替换文字
          </button>
        </div>
        {mode === 'format' ? (
          <>
            <div className="rename-fields">
              <label>
                名称格式
                <input
                  ref={field}
                  type="text"
                  className="field"
                  maxLength={240}
                  value={pattern}
                  onChange={(e) => setPattern(e.target.value)}
                />
              </label>
              <label>
                起始编号
                <input
                  type="number"
                  className="field"
                  min={0}
                  max={999999999}
                  value={start}
                  onChange={(e) => setStart(e.target.value)}
                />
              </label>
            </div>
            <div className="tag-cloud">
              {tokens.map(([label, token]) => (
                <button className="tag" type="button" key={token} onClick={() => insert(token)}>
                  {label} {token}
                </button>
              ))}
            </div>
            <p className="dialog-hint">序号用 %N，%NNN 补足三位。日期可用 %D、%DD 或 %DDD。</p>
          </>
        ) : (
          <>
            <div className="rename-fields replace-text">
              <label>
                查找文字
                <input
                  type="text"
                  className="field"
                  maxLength={240}
                  value={find}
                  onChange={(e) => setFind(e.target.value)}
                />
              </label>
              <label>
                替换为
                <input
                  type="text"
                  className="field"
                  maxLength={240}
                  placeholder="留空即可删除"
                  value={replacement}
                  onChange={(e) => setReplacement(e.target.value)}
                />
              </label>
            </div>
            <p className="dialog-hint">匹配所有相同文字，区分大小写。扩展名和原件保持不变。</p>
          </>
        )}
        <div className="line rename-pages">
          <span>预览 · 按选中顺序</span>
          <span>
            <IconButton
              icon={ChevronLeft}
              title="上一页"
              size={14}
              disabled={page === 0}
              onClick={() => setPage(page - 1)}
            />
            {page + 1} / {Math.ceil(items.length / pageSize)}
            <IconButton
              icon={ChevronRight}
              title="下一页"
              size={14}
              disabled={(page + 1) * pageSize >= items.length}
              onClick={() => setPage(page + 1)}
            />
          </span>
        </div>
        <div className="rename-preview">
          {items.slice(page * pageSize, (page + 1) * pageSize).map((item, i) => {
            const name = renameOne(item, spec, i + page * pageSize);
            return (
              <div key={item.id}>
                <span title={item.name}>{item.name}</span>
                <ArrowRight size={14} />
                <span className={item.name !== name ? 'accent' : ''} title={name}>
                  {name || '（空）'}
                </span>
              </div>
            );
          })}
        </div>
        {error || info?.error ? (
          <p className="danger" role="alert">
            {error || info?.error}
          </p>
        ) : (
          <p className="dialog-hint" role="status">
            {!info
              ? '正在检查名称…'
              : !info.changes.size
                ? '没有需要修改的名称'
                : info.collisions
                  ? info.collisions + ' 项与其他名称重复，批量导出时将自动编号。'
                  : '仅修改库内名称，可一次撤销。'}
          </p>
        )}
        <div className="dialog-actions">
          <button className="btn" type="button" disabled={saving} onClick={close}>
            取消
          </button>
          <button className="btn primary" disabled={!ready}>
            {saving ? '正在保存…' : '重命名 ' + (info?.changes.size ?? 0) + ' 项'}
          </button>
        </div>
      </form>
    </Modal>
  );
}
