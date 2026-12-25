// SPDX-License-Identifier: AGPL-3.0-only
import { useState, useRef, type PointerEvent, type CSSProperties } from 'react';
import { PencilLine, X } from 'lucide-react';
import { formatDuration, isVideo, type Asset, type Mark, type Region } from '../core/model.ts';
import { localPoint, regionBetween } from '../core/marks.ts';
import { IconButton, Modal } from './common.tsx';
import { useDesk, messageOf, type ModalRequest } from './desk.ts';

export function MarkEditor({
  request,
  close,
}: {
  request: Extract<ModalRequest, { type: 'mark' }>;
  close: () => void;
}) {
  const { lib, toast } = useDesk();
  const { assetId, mark } = request;
  const [text, setText] = useState(mark.text);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const title = (mark.id ? '编辑' : '添加') + (mark.kind === 'time' ? '视频笔记' : '区域标注');
  async function save() {
    if (!text.trim() || saving) return;
    setSaving(true);
    try {
      await lib.saveMark(assetId, { ...mark, text });
      close();
      toast('已' + title, true);
    } catch (err) {
      setError(messageOf(err));
      setSaving(false);
    }
  }
  return (
    <Modal
      title={title}
      close={() => {
        if (!saving) close();
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        {mark.kind === 'time' && <p className="mark-time">时间点 · {formatDuration(mark.time)}</p>}
        <textarea
          autoFocus
          className="field mark-input"
          aria-label="标注内容"
          placeholder="写下想法，可通过搜索找回"
          value={text}
          maxLength={4096}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (!e.nativeEvent.isComposing && e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              void save();
            }
          }}
        />
        {error && (
          <p className="danger" role="alert">
            {error}
          </p>
        )}
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={close} disabled={saving}>
            取消
          </button>
          <button
            className="btn primary"
            disabled={saving || !text.trim()}
            title="Ctrl / ⌘ + Enter"
          >
            保存标注
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function MarkList({ item, reveal }: { item: Asset; reveal: (mark: Mark) => void }) {
  const { lib, run, show } = useDesk();
  return (
    <section className="inspector-section marks">
      <h3>
        {isVideo(item.ext) ? '视频笔记' : '区域标注'} · {item.marks?.length}
      </h3>
      <div className="mark-list">
        {item.marks?.map((m, i) => (
          <div className="mark-row" key={m.id}>
            <button className="mark-label" title={m.text} onClick={() => reveal(m)}>
              <b>{m.kind === 'time' ? formatDuration(m.time) : i + 1}</b>
              <span>{m.text}</span>
            </button>
            <IconButton
              title={'编辑标注 ' + (i + 1)}
              icon={PencilLine}
              size={14}
              onClick={() => show({ type: 'mark', assetId: item.id, mark: m })}
            />
            <IconButton
              title={'删除标注 ' + (i + 1)}
              icon={X}
              size={14}
              onClick={() => run(lib.removeMark(item.id, m.id), '已删除标注', true)}
            />
          </div>
        ))}
      </div>
    </section>
  );
}

function rect(region: Region): CSSProperties {
  return {
    left: region.x * 100 + '%',
    top: region.y * 100 + '%',
    width: region.width * 100 + '%',
    height: region.height * 100 + '%',
  };
}
export function MarkOverlay({
  item,
  drawing,
  selected,
  onSelect,
  onDraw,
  zoom,
}: {
  item: Asset;
  drawing: boolean;
  selected?: string;
  onSelect: (mark: Mark) => void;
  onDraw: (r: Region) => void;
  zoom: number;
}) {
  const { toast } = useDesk();
  const [draft, setDraft] = useState<Region>();
  const start = useRef<{ x: number; y: number; pointer: number } | null>(null);
  function cancel() {
    start.current = null;
    setDraft(undefined);
  }
  function update(e: PointerEvent<HTMLDivElement>, finish = false) {
    if (!start.current || start.current.pointer !== e.pointerId) return;
    const bounds = e.currentTarget.getBoundingClientRect();
    const next = regionBetween(start.current, localPoint(e.clientX, e.clientY, bounds));
    if (!finish) {
      setDraft(next);
      return;
    }
    cancel();
    if (next.width * bounds.width < 4 || next.height * bounds.height < 4) {
      toast('请在图片上拖动框选区域');
      return;
    }
    onDraw(next);
  }
  return (
    <div
      className={'mark-overlay' + (drawing ? ' drawing' : '')}
      style={{ '--inverse': 1 / zoom } as CSSProperties}
      onDoubleClick={(e) => e.stopPropagation()}
      onPointerDown={(e) => {
        e.stopPropagation();
        if (!drawing || e.button !== 0 || start.current) return;
        const point = localPoint(e.clientX, e.clientY, e.currentTarget.getBoundingClientRect());
        start.current = { ...point, pointer: e.pointerId };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => update(e)}
      onPointerUp={(e) => update(e, true)}
      onPointerCancel={cancel}
      onLostPointerCapture={cancel}
    >
      {item.marks?.map(
        (m, i) =>
          m.kind === 'area' && (
            <button
              className={'mark-rect' + (m.id === selected ? ' selected' : '')}
              key={m.id}
              title={m.text}
              aria-label={'查看标注 ' + (i + 1)}
              style={rect(m.region)}
              disabled={drawing}
              onClick={() => onSelect(m)}
            >
              <span>{i + 1}</span>
            </button>
          ),
      )}
      {draft && <div className="mark-rect selected" style={rect(draft)} />}
    </div>
  );
}
