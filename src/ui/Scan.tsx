// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  Check,
  ChevronLeft,
  ChevronRight,
  CircleCheck,
  Columns2,
  CopyCheck,
  FolderClosed,
  Heart,
  ScanSearch,
  Star,
  Undo2,
} from 'lucide-react';
import { formatBytes, type Asset } from '../core/model.ts';
import { scanImages, thresholds, type Sensitivity } from '../core/scan.ts';
import { IconButton, Modal } from './common.tsx';
import { Compare } from './Compare.tsx';
import { useDesk, messageOf, isEditable } from './desk.ts';
import { Thumbnail } from './media.tsx';

const modes = { strict: '严格', balanced: '均衡', loose: '宽松' };
const names = (item: Asset) => item.name + '.' + item.ext;
type Results = { groups: Asset[][]; index: number };
type UndoEntry = { before: Results; revision: number; count: number };

function ScanSetup({ start }: { start: (all: boolean, mode: Sensitivity) => void }) {
  const { summary, items, filters, busy } = useDesk();
  const onlyAll = filters.scope === 'trash' || !items.length;
  const [preferAll, setAll] = useState(false);
  const all = onlyAll || preferAll;
  const [mode, setMode] = useState<Sensitivity>('balanced');
  const [bits, color, aspect] = thresholds[mode];
  return (
    <>
      <p className="scan-explain">
        通过画面指纹、主色与宽高比查找近似图片。跳过视频、回收站和无主色的图片。
      </p>
      <div className="scan-field">
        <label htmlFor="scan-scope">扫描范围</label>
        <select
          id="scan-scope"
          className="field"
          disabled={onlyAll}
          value={all ? 'all' : 'current'}
          onChange={(e) => setAll(e.target.value === 'all')}
        >
          <option value="current">当前结果 · {items.length.toLocaleString()} 项</option>
          <option value="all">整个素材库 · {summary.total.toLocaleString()} 项</option>
        </select>
      </div>
      <div className="scan-field">
        <span>匹配程度</span>
        <div className="segmented" role="group" aria-label="匹配程度">
          {(Object.keys(modes) as Sensitivity[]).map((id) => (
            <button
              className={mode === id ? 'active' : ''}
              aria-pressed={mode === id}
              key={id}
              onClick={() => setMode(id)}
            >
              {modes[id]}
            </button>
          ))}
        </div>
      </div>
      <p className="scan-spec">
        指纹差 ≤ {bits} 位　色差 ≤ {color}　宽高比偏差 ≤ {aspect * 100}%
      </p>
      <div className="scan-row scan-actions">
        <small>{busy ? '导入完成后可开始扫描' : '只列出候选图片，不自动合并。'}</small>
        <button className="btn primary" disabled={busy} onClick={() => start(all, mode)}>
          <ScanSearch size={16} />
          开始扫描
        </button>
      </div>
    </>
  );
}

function ScanCard({ item, keep, compare }: { item: Asset; keep: boolean; compare: () => void }) {
  const { lib } = useDesk();
  return (
    <div className="scan-card">
      <button
        className="scan-photo checker"
        onClick={compare}
        aria-label={keep ? '对比保留图' : '对比候选图'}
      >
        <Thumbnail item={item} lib={lib} />
        <span className={keep ? 'is-keeper' : ''}>
          {keep && <Check size={13} />}
          {keep ? '保留图' : '候选图'}
        </span>
      </button>
      <div className="scan-row">
        <b title={names(item)}>{names(item)}</b>
        {!!item.rating && (
          <span className="scan-rating">
            <Star size={13} />
            {item.rating}
          </span>
        )}
        {item.favorite && <Heart className="scan-favorite" size={14} aria-label="已收藏" />}
      </div>
      <small>
        {item.width} × {item.height} · {formatBytes(item.size)}
      </small>
      <div className="scan-meta" title={item.tags.join('　')}>
        <span>{item.tags.length ? item.tags.join(' · ') : '无标签'}</span>
        <FolderClosed size={13} />
        {item.folders.length}
      </div>
    </div>
  );
}

function MergeConfirm({
  keep,
  targets,
  back,
  submit,
  saving,
  error,
}: {
  keep: Asset;
  targets: Asset[];
  back: () => void;
  submit: () => void;
  saving: boolean;
  error: string;
}) {
  const [page, setPage] = useState(0);
  const perPage = 5;
  return (
    <Modal
      title="确认合并相似图片"
      close={() => {
        if (!saving) back();
      }}
    >
      <div className="scan-confirm">
        <p>
          保留 <strong>{names(keep)}</strong>。仅将以下 {targets.length} 张已勾选的图片移入回收站。
        </p>
        <ul>
          {targets.slice(page * perPage, (page + 1) * perPage).map((item) => (
            <li key={item.id} title={names(item)}>
              {names(item)}
            </li>
          ))}
        </ul>
        {targets.length > perPage && (
          <div className="scan-row">
            <IconButton
              title="上一页"
              icon={ChevronLeft}
              disabled={!page}
              onClick={() => setPage(page - 1)}
            />
            <small>
              {page + 1} / {Math.ceil(targets.length / perPage)}
            </small>
            <IconButton
              title="下一页"
              icon={ChevronRight}
              disabled={(page + 1) * perPage >= targets.length}
              onClick={() => setPage(page + 1)}
            />
          </div>
        )}
        <p>
          合并标签、文件夹和备注，取最高评分，保留任一收藏。优先保留所选图的来源，其余链接和候选图的标注文字追加到备注。区域坐标留在各自原图。
        </p>
        <p className="scan-spec">原文件不变。合并后可点「撤销」，或关闭窗口按 Ctrl / ⌘ + Z。</p>
        {error && (
          <p role="alert" className="danger">
            {error}
          </p>
        )}
        <div className="dialog-actions">
          <button className="btn" onClick={back} disabled={saving}>
            返回检查
          </button>
          <button className="btn primary" onClick={submit} disabled={saving}>
            {saving ? '正在合并…' : '确认合并'}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function ScanGroup({
  results,
  changeGroup,
  merge,
  error,
  saving,
}: {
  results: Results;
  changeGroup: (n: number) => void;
  merge: (keep: Asset, targets: Asset[]) => void;
  error: string;
  saving: boolean;
}) {
  const { lib } = useDesk();
  const { groups, index } = results;
  const group = groups[index];
  const [keep, setKeep] = useState(group[0]);
  const [cursor, setCursor] = useState(0);
  const [marked, setMarked] = useState(new Set<Asset>());
  const [compare, setCompare] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const candidates = useMemo(() => group.filter((a) => a !== keep), [group, keep]);
  const current = candidates[cursor];
  const first = Math.max(0, Math.min(cursor - 2, candidates.length - 5));
  function step(n: number) {
    if (n >= 0 && n < candidates.length) setCursor(n);
  }
  function toggle() {
    const next = new Set(marked);
    if (next.has(current)) next.delete(current);
    else next.add(current);
    setMarked(next);
  }
  function swap() {
    setCursor(group.filter((a) => a !== current).indexOf(keep));
    setKeep(current);
    // Changing the retained image changes the decision. Reconfirm all copies.
    setMarked(new Set());
  }
  useEffect(() => {
    if (compare || confirm || saving) return;
    function onKey(e: KeyboardEvent) {
      if (
        e.defaultPrevented ||
        e.isComposing ||
        e.ctrlKey ||
        e.metaKey ||
        e.altKey ||
        isEditable(e.target)
      )
        return;
      if (e.key === 'ArrowLeft') step(cursor - 1);
      else if (e.key === 'ArrowRight') step(cursor + 1);
      else if (e.key === 'ArrowUp') changeGroup(index - 1);
      else if (e.key === 'ArrowDown') changeGroup(index + 1);
      else if (e.key === 'PageUp') changeGroup(Math.max(0, index - 10));
      else if (e.key === 'PageDown') changeGroup(Math.min(groups.length - 1, index + 10));
      else if (e.key === 'Home') changeGroup(0);
      else if (e.key === 'End') changeGroup(groups.length - 1);
      else if (e.key.toLowerCase() === 'c') setCompare(true);
      else return;
      e.preventDefault();
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });
  return (
    <>
      <div className="scan-row scan-pages">
        <div className="scan-pager">
          <IconButton
            icon={ChevronLeft}
            title="上一组"
            disabled={!index || saving}
            onClick={() => changeGroup(index - 1)}
          />
          <strong aria-live="polite">
            第 {index + 1} / {groups.length} 组
          </strong>
          <IconButton
            icon={ChevronRight}
            title="下一组"
            disabled={index + 1 === groups.length || saving}
            onClick={() => changeGroup(index + 1)}
          />
        </div>
        <button className="btn compact" onClick={() => setCompare(true)} title="全屏对比 (C)">
          <Columns2 size={14} />
          全屏对比
        </button>
      </div>
      <div className="scan-pair">
        <ScanCard item={keep} keep compare={() => setCompare(true)} />
        <ScanCard item={current} keep={false} compare={() => setCompare(true)} />
        <button
          className="btn compact"
          title="更换保留图会清空本组勾选"
          disabled={saving}
          onClick={swap}
        >
          <ArrowLeftRight size={14} />
          保留右图
        </button>
        <button
          className={'btn compact scan-pick' + (marked.has(current) ? ' picked' : '')}
          disabled={saving}
          onClick={toggle}
          aria-pressed={marked.has(current)}
          aria-label="勾选当前候选图"
        >
          <span>{marked.has(current) && <Check size={13} />}</span>
          {marked.has(current) ? '已勾选合并' : '勾选合并'}
        </button>
      </div>
      {candidates.length > 1 && (
        <div className="scan-pager scan-strip">
          <IconButton
            icon={ChevronLeft}
            title="上一张候选图"
            disabled={!cursor}
            onClick={() => step(cursor - 1)}
          />
          {candidates.slice(first, first + 5).map((item, i) => (
            <button
              key={item.id}
              title={names(item)}
              aria-label={'候选图 ' + (first + i + 1)}
              className="scan-mini"
              aria-pressed={cursor === first + i}
              onClick={() => step(first + i)}
            >
              <Thumbnail item={item} lib={lib} />
              {marked.has(item) && <Check size={14} />}
            </button>
          ))}
          <IconButton
            icon={ChevronRight}
            title="下一张候选图"
            disabled={cursor === candidates.length - 1}
            onClick={() => step(cursor + 1)}
          />
          <small>
            {cursor + 1} / {candidates.length}
          </small>
        </div>
      )}
      <div className="scan-row scan-actions">
        <small>仅合并已勾选的候选图。换组或更换保留图会清空勾选。</small>
        <button
          className="btn primary"
          disabled={!marked.size || saving}
          onClick={() => setConfirm(true)}
        >
          <CopyCheck size={15} />
          合并 {marked.size} 张
        </button>
      </div>
      {compare && <Compare pair={[keep, current]} close={() => setCompare(false)} />}
      {confirm && (
        <MergeConfirm
          keep={keep}
          targets={[...marked]}
          back={() => setConfirm(false)}
          submit={() => merge(keep, [...marked])}
          saving={saving}
          error={error}
        />
      )}
    </>
  );
}

export function Scan({ close }: { close: () => void }) {
  const { lib, items, toast } = useDesk();
  const [progress, setProgress] = useState<number | null>(null);
  const [results, setResults] = useState<Results>();
  const [undo, setUndo] = useState<UndoEntry>();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const job = useRef<AbortController | null>(null);
  useEffect(() => () => job.current?.abort(), []);
  function stop() {
    job.current?.abort();
    job.current = null;
    setProgress(null);
  }
  function done() {
    if (saving) return;
    stop();
    close();
    if (undo?.revision === lib.snapshot()) toast('已合并 ' + undo.count + ' 张候选图', true);
  }
  async function start(all: boolean, mode: Sensitivity) {
    if (job.current || saving) return;
    const controller = new AbortController();
    job.current = controller;
    setError('');
    setUndo(undefined);
    setProgress(0);
    try {
      const input = all ? Array.from(lib.catalog.assets.values()) : items;
      const groups = await scanImages(input, mode, controller.signal, (p) => {
        if (!controller.signal.aborted) setProgress(p);
      });
      if (!controller.signal.aborted) setResults({ groups, index: 0 });
    } catch (err) {
      if (!controller.signal.aborted) setError(messageOf(err));
    } finally {
      if (job.current === controller) {
        job.current = null;
        setProgress(null);
      }
    }
  }
  function changeGroup(index: number) {
    if (!results || index < 0 || index >= results.groups.length || saving) return;
    setError('');
    setResults({ ...results, index });
  }
  async function merge(keep: Asset, targets: Asset[]) {
    if (!results || saving) return;
    setSaving(true);
    setError('');
    try {
      const { index } = results;
      const skip = new Set([keep, ...targets]);
      await lib.mergeImages(keep, targets);
      const groups = results.groups.slice();
      const rest = groups[index].filter((item) => !skip.has(item));
      if (rest.length) groups[index] = [lib.get(keep.id)!, ...rest];
      else groups.splice(index, 1);
      setResults({ groups, index: Math.max(0, Math.min(index, groups.length - 1)) });
      setUndo({ before: results, revision: lib.snapshot(), count: targets.length });
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setSaving(false);
    }
  }
  async function restore() {
    if (!undo || saving) return;
    setSaving(true);
    setError('');
    try {
      await lib.undo(undo.revision);
      setResults(undo.before);
      setUndo(undefined);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setSaving(false);
    }
  }
  const activeGroup = results?.groups[results.index];
  return (
    <Modal title="相似图查重" close={done}>
      <div className={'scan' + (activeGroup ? ' reviewing' : '')}>
        {error && (
          <p className="danger" role="alert">
            {error}
          </p>
        )}
        <div hidden={progress !== null || !!results}>
          <ScanSetup start={start} />
        </div>
        {progress !== null && (
          <div className="scan-running">
            <div className="scan-row">
              <strong>正在比对图片…</strong>
              <span>{Math.round(progress * 100)}%</span>
            </div>
            <div
              className="scan-track"
              role="progressbar"
              aria-label="扫描进度"
              aria-valuenow={Math.round(progress * 100)}
            >
              <span style={{ transform: 'scaleX(' + progress + ')' }} />
            </div>
            <button className="btn" onClick={stop}>
              取消扫描
            </button>
          </div>
        )}
        {results && (
          <>
            {undo && (
              <div className="scan-row scan-success" role="status">
                <CircleCheck size={17} />
                <span>已合并 {undo.count} 张候选图，副本已移入回收站</span>
                <button className="quiet-link" onClick={restore} disabled={saving}>
                  <Undo2 size={15} />
                  撤销
                </button>
              </div>
            )}
            {activeGroup ? (
              <ScanGroup
                key={activeGroup[0].id + '-' + activeGroup.length}
                results={results}
                changeGroup={changeGroup}
                merge={merge}
                error={error}
                saving={saving}
              />
            ) : (
              <div className="scan-empty">
                <ScanSearch size={32} />
                <strong>{undo ? '本次查重已完成' : '没有找到相似图片'}</strong>
                {!undo && <small>可扩大扫描范围或放宽匹配程度。</small>}
              </div>
            )}
            <div className="scan-row scan-end">
              <button
                className="quiet-link"
                disabled={saving}
                onClick={() => {
                  setResults(undefined);
                  setUndo(undefined);
                  setError('');
                }}
              >
                重新设置
              </button>
              {activeGroup && (
                <small>
                  上下键切组　左右键切图　C 对比
                  {results.groups.length > 10 && '　Page Up / Down 跳十组'}
                </small>
              )}
              <button className="btn compact" onClick={done} disabled={saving}>
                完成
              </button>
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}
