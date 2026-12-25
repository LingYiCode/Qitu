// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useState } from 'react';
import {
  Aperture,
  ArchiveRestore,
  ArrowLeft,
  Check,
  ChevronRight,
  Columns2,
  Download,
  ExternalLink,
  FolderClosed,
  FolderMinus,
  FolderPlus,
  Heart,
  Info,
  Maximize,
  PanelRightClose,
  PencilLine,
  Plus,
  ScanSearch,
  Hash,
  Trash2,
  X,
} from 'lucide-react';
import { MarkList } from './Marks.tsx';
import { Choices, useFolderPath } from './Choices.tsx';
import {
  folderPath,
  formatBytes,
  formatDuration,
  sourceLink,
  type Asset,
  type Mark,
} from '../core/model.ts';
import { IconButton, MenuItem, Popup, Rating } from './common.tsx';
import { idList, useDesk, formatDate } from './desk.ts';
import { Thumbnail } from './media.tsx';

function FolderChoices({ items, close }: { items: Asset[]; close: () => void }) {
  const { lib, run, show } = useDesk();
  const folders = lib.catalog.folders;
  const pathFor = useFolderPath(folders);
  return (
    <>
      <MenuItem
        icon={FolderPlus}
        onClick={() => {
          close();
          show({ type: 'folder', assign: idList(items) });
        }}
      >
        新建文件夹并加入
      </MenuItem>
      {folders.length > 0 && <hr />}
      <Choices items={folders} name={(f) => f.name} threshold={7} label="查找文件夹">
        {(page) => (
          <div className="folder-choices">
            {page.map((f) => {
              const has = items.every((a) => a.folders.includes(f.id));
              return (
                <MenuItem
                  key={f.id}
                  icon={FolderClosed}
                  checked={has}
                  onClick={() => {
                    close();
                    run(
                      lib.assign(idList(items), f.id, has),
                      (has ? '已移出' : '已加入') + '「' + f.name + '」',
                      true,
                    );
                  }}
                >
                  {pathFor(f.id)}
                </MenuItem>
              );
            })}
          </div>
        )}
      </Choices>
    </>
  );
}
export function ItemMenu({ items, close }: { items: Asset[]; close: () => void }) {
  const {
    lib,
    filters,
    preview,
    favorite,
    trash,
    purge,
    tag,
    show,
    rename,
    navigate,
    run,
    inspect,
    exportItems,
  } = useDesk();
  const [sub, setSub] = useState(false);
  const first = items[0];
  if (!first) return null;
  function go(fn: () => void) {
    close();
    fn();
  }
  if (sub)
    return (
      <>
        <MenuItem icon={ArrowLeft} onClick={() => setSub(false)}>
          返回
        </MenuItem>
        <hr />
        <FolderChoices items={items} close={close} />
      </>
    );
  return (
    <>
      {items.length > 1 && <h4>已选 {items.length.toLocaleString()} 项</h4>}
      {items.length === 1 && (
        <MenuItem icon={Maximize} shortcut="空格" onClick={() => go(() => preview(first))}>
          预览
        </MenuItem>
      )}
      <MenuItem icon={Info} shortcut="I" onClick={() => go(() => inspect(true))}>
        素材详情
      </MenuItem>
      {!first.removed && (
        <>
          <MenuItem icon={Heart} shortcut="F" onClick={() => go(() => favorite(items))}>
            {items.every((a) => a.favorite) ? '取消收藏' : '加入收藏'}
          </MenuItem>
          <MenuItem icon={PencilLine} shortcut="F2" onClick={() => go(() => rename(items))}>
            {items.length === 1 ? '重命名' : '批量重命名'}
          </MenuItem>
          <MenuItem icon={Hash} shortcut="T" onClick={() => go(() => tag(items))}>
            添加标签
          </MenuItem>
          <MenuItem
            icon={FolderPlus}
            shortcut="Shift J"
            onClick={() => go(() => show({ type: 'jump', assign: idList(items) }))}
          >
            快速归类
          </MenuItem>
          <MenuItem icon={FolderPlus} onClick={() => setSub(true)}>
            加入文件夹 <ChevronRight size={13} />
          </MenuItem>
          {filters.scope === 'folder' &&
            items.some((item) => item.folders.includes(filters.folder)) && (
              <MenuItem
                icon={FolderMinus}
                onClick={() =>
                  go(() =>
                    run(lib.assign(idList(items), filters.folder, true), '已移出当前文件夹', true),
                  )
                }
              >
                移出当前文件夹
              </MenuItem>
            )}
          {items.length === 1 && (
            <MenuItem icon={ScanSearch} onClick={() => go(() => navigate({ similar: first.id }))}>
              查找相似素材
            </MenuItem>
          )}
        </>
      )}
      <hr />
      <MenuItem icon={Download} onClick={() => go(() => exportItems(items))}>
        导出原文件
      </MenuItem>
      <MenuItem
        icon={first.removed ? ArchiveRestore : Trash2}
        danger={!first.removed}
        shortcut="Del"
        onClick={() => go(() => trash(items))}
      >
        {first.removed ? '恢复素材' : '移入回收站'}
      </MenuItem>
      {!!first.removed && (
        <MenuItem icon={Trash2} danger onClick={() => go(() => purge(items))}>
          彻底删除
        </MenuItem>
      )}
    </>
  );
}

function Editable({ item, field }: { item: Asset; field: 'source' | 'note' | 'name' }) {
  const { lib, run } = useDesk();
  const [text, setText] = useState(item[field]);
  useEffect(() => setText(item[field]), [item.id, item[field]]);
  const placeholder = { source: '粘贴来源网址', note: '添加备注…', name: '素材名称' }[field];
  const save = () => {
    const value = text.trim();
    if (!value && field === 'name') {
      setText(item.name);
      return;
    }
    if (value !== item[field]) run(lib.edit([item.id], '修改信息', () => ({ [field]: value })));
  };
  if (field === 'note')
    return (
      <textarea
        aria-label="备注"
        className="field notes"
        value={text}
        placeholder={placeholder}
        rows={3}
        onChange={(e) => setText(e.target.value)}
        onBlur={save}
        onKeyDown={(e) => {
          if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') e.currentTarget.blur();
        }}
      />
    );
  return (
    <input
      aria-label={placeholder}
      className={'field ' + (field === 'name' ? 'name-input' : '')}
      value={text}
      placeholder={placeholder}
      onChange={(e) => setText(e.target.value)}
      onBlur={save}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
        if (e.key === 'Escape') {
          setText(item[field]);
          e.stopPropagation();
        }
      }}
    />
  );
}

function Tags({ items }: { items: Asset[] }) {
  const { lib, summary, run } = useDesk();
  const [draft, setDraft] = useState('');
  const common = items[0].tags.filter((t) => items.every((a) => a.tags.includes(t)));
  function submit(value: string) {
    const tags = value
      .split(/[,，\n]+/)
      .map((t) => t.trim())
      .filter(Boolean);
    if (!tags.length) return;
    run(lib.tag(idList(items), tags), '已添加标签', true);
    setDraft('');
  }
  return (
    <section className="inspector-section inspector-tags">
      <h3>
        {items.length > 1 ? '共同标签' : '标签'}
        <span>回车确认</span>
      </h3>
      <div className="tag-box">
        {common.map((t) => (
          <button
            className="chip"
            title={'移除 ' + t}
            key={t}
            onClick={() => run(lib.tag(idList(items), [t], true), '已移除标签', true)}
          >
            {t}
            <X size={12} />
          </button>
        ))}
        <input
          placeholder="添加标签"
          aria-description="按回车确认，多个标签用逗号分隔"
          aria-label="添加标签"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
              e.preventDefault();
              submit(draft);
            }
          }}
        />
        {draft.trim() && (
          <IconButton title="确认标签" onClick={() => submit(draft)} icon={Check} size={14} />
        )}
      </div>
      <div className="suggestions">
        {[...summary.tags.keys()]
          .filter(
            (t) => !common.includes(t) && t.toLowerCase().includes(draft.trim().toLowerCase()),
          )
          .slice(0, 6)
          .map((t) => (
            <button className="quiet-link" key={t} onClick={() => submit(t)}>
              <Plus size={12} /> {t}
            </button>
          ))}
      </div>
    </section>
  );
}

function Palette({ item }: { item: Asset }) {
  const { toast, filter, run } = useDesk();
  if (!item.colors.length) return null;
  return (
    <section className="inspector-section palette">
      <h3>
        主色调 <span>单击复制 · 右键筛选</span>
      </h3>
      <div>
        {item.colors.map((color) => (
          <button
            key={color}
            data-color={color.toUpperCase()}
            aria-label={'复制 ' + color}
            style={{ background: color }}
            onClick={() => {
              if (!navigator.clipboard) {
                toast(color.toUpperCase());
                return;
              }
              run(
                navigator.clipboard.writeText(color.toUpperCase()),
                '已复制 ' + color.toUpperCase(),
              );
            }}
            onContextMenu={(e) => {
              e.preventDefault();
              filter({ color });
            }}
          />
        ))}
      </div>
    </section>
  );
}

export function Inspector({
  close,
  onMark,
}: { close?: () => void; onMark?: (mark: Mark) => void } = {}) {
  const {
    selected,
    focus,
    lib,
    favorite,
    trash,
    inspect,
    preview,
    run,
    rename,
    navigate,
    purge,
    exportItems,
  } = useDesk();
  const item = focus ?? selected[0];
  const many = selected.length > 1;
  const url = sourceLink(item?.source ?? '');
  const starred = selected.every((a) => a.favorite);
  const folders = item?.folders.filter((id) => selected.every((a) => a.folders.includes(id))) ?? [];
  const details = !item
    ? []
    : many
      ? [
          ['素材', selected.length.toLocaleString() + ' 项'],
          ['合计大小', formatBytes(selected.reduce((n, a) => n + a.size, 0))],
        ]
      : [
          ['文件格式', item.ext.toUpperCase()],
          ['尺寸', item.width + ' × ' + item.height],
          ['文件大小', formatBytes(item.size)],
          ...(item.duration ? [['时长', formatDuration(item.duration)]] : []),
          ['添加日期', formatDate(item.created)],
          ['修改日期', formatDate(item.modified)],
        ];
  return (
    <aside className="inspector">
      <div className="inspector-head">
        <b>{many ? '已选 ' + selected.length.toLocaleString() + ' 项' : '素材详情'}</b>
        <IconButton
          title="收起详情"
          icon={PanelRightClose}
          size={16}
          onClick={close ?? (() => inspect(false))}
        />
      </div>
      {!item ? (
        <div className="inspector-none">
          <Aperture size={32} />
          <p>选中素材查看详情</p>
        </div>
      ) : (
        <>
          <div className="inspector-content" key={item.id}>
            {!many && !close && (
              <button className="hero-thumb checker" onClick={() => preview(item)} title="查看原图">
                <Thumbnail lib={lib} item={item} surface="inspector" />
                <span className="hero-hint" aria-hidden="true">
                  <Maximize size={13} />
                  空格预览
                </span>
              </button>
            )}
            {many && (
              <div className="mini-stack">
                {selected.slice(0, 4).map((a) => (
                  <span key={a.id}>
                    <Thumbnail lib={lib} item={a} surface="strip" />
                  </span>
                ))}
              </div>
            )}
            {item.removed ? (
              <button className="btn primary full" onClick={() => trash(selected)}>
                <ArchiveRestore size={15} />
                恢复素材
              </button>
            ) : (
              <>
                {many ? (
                  <button className="btn full" onClick={() => rename(selected)}>
                    <PencilLine size={14} />
                    批量重命名
                  </button>
                ) : (
                  <Editable item={item} field="name" />
                )}
                <div className="line controls">
                  <Rating
                    value={
                      many && !selected.every((a) => a.rating === item.rating) ? 0 : item.rating
                    }
                    set={(rating) =>
                      run(
                        lib.edit(idList(selected), '评分', () => ({ rating })),
                        '评分已更新',
                        true,
                      )
                    }
                  />
                  <button
                    className={'heart icon-button' + (starred ? ' liked' : '')}
                    aria-label={starred ? '取消收藏' : '收藏'}
                    aria-keyshortcuts="F"
                    title={starred ? '取消收藏 (F)' : '收藏 (F)'}
                    aria-pressed={starred}
                    onClick={() => favorite(selected)}
                  >
                    <Heart size={18} />
                  </button>
                </div>
                {!many && !!item.marks?.length && (
                  <MarkList item={item} reveal={onMark ?? ((mark) => preview(item, mark))} />
                )}
                {!many && <Palette item={item} />}
                <Tags items={selected} />
                <section className="inspector-section">
                  <h3>
                    {many ? '共同文件夹' : '文件夹'}
                    <Popup title="加入文件夹" trigger={<Plus size={15} />} width={224}>
                      {(close) => <FolderChoices items={selected} close={close} />}
                    </Popup>
                  </h3>
                  {folders.length === 0 && (
                    <p className="muted">{many ? '没有共同文件夹' : '未分类'}</p>
                  )}
                  {folders.map((id) => (
                    <div key={id} className="folder-link">
                      <button onClick={() => navigate({ scope: 'folder', folder: id })}>
                        <FolderClosed size={14} />
                        <span>{folderPath(lib.catalog.folders, id)}</span>
                      </button>
                      <IconButton
                        title="移出文件夹"
                        size={13}
                        icon={X}
                        onClick={() =>
                          run(lib.assign(idList(selected), id, true), '已移出文件夹', true)
                        }
                      />
                    </div>
                  ))}
                </section>
                {!many && (
                  <section className="inspector-section">
                    <h3>
                      来源{' '}
                      {url && (
                        <a target="_blank" rel="noopener noreferrer" href={url} title="打开来源">
                          <ExternalLink size={14} />
                        </a>
                      )}
                    </h3>
                    <Editable item={item} field="source" />
                    <h3 className="note-heading">备注</h3>
                    <Editable item={item} field="note" />
                  </section>
                )}
              </>
            )}
            <section className="inspector-section">
              <h3>文件信息</h3>
              <dl>
                {details.map(([key, value]) => (
                  <div key={key}>
                    <dt>{key}</dt>
                    <dd>{value}</dd>
                  </div>
                ))}
              </dl>
            </section>
            {!many && !item.removed && (
              <button className="btn full" onClick={() => navigate({ similar: item.id })}>
                <ScanSearch size={16} />
                查找相似素材
              </button>
            )}
          </div>
          <div className="inspector-footer">
            <button className="btn" onClick={() => exportItems(selected)}>
              <Download size={15} />
              导出原文件
            </button>
            <IconButton
              title={item.removed ? '彻底删除' : '移入回收站'}
              icon={Trash2}
              className="danger"
              onClick={() => (item.removed ? purge(selected) : trash(selected))}
            />
          </div>
        </>
      )}
    </aside>
  );
}

export function SelectionBar() {
  const { selected, lib, select, tag, favorite, trash, compare } = useDesk();
  if (selected.length < 2) return null;
  return (
    <div className="selection-bar">
      <b>已选 {selected.length.toLocaleString()}</b>
      {compare && <IconButton icon={Columns2} title="双图对比 (C)" onClick={compare} />}
      {!selected[0].removed && (
        <>
          <IconButton icon={Heart} title="批量收藏" onClick={() => favorite(selected)} />
          <IconButton icon={Hash} title="批量打标" onClick={() => tag(selected)} />
          <Popup title="批量加入文件夹" trigger={<FolderPlus size={16} />} width={234}>
            {(close) => <FolderChoices items={selected} close={close} />}
          </Popup>
        </>
      )}
      <Popup title="更多批量操作" trigger={<ChevronRight size={17} />} width={225}>
        {(close) => <ItemMenu items={selected} close={close} />}
      </Popup>
      <IconButton
        icon={selected[0].removed ? ArchiveRestore : Trash2}
        title={selected[0].removed ? '批量恢复' : '批量移入回收站'}
        onClick={() => trash(selected)}
      />
      <IconButton icon={X} title="取消选择" onClick={() => select([])} />
      <span className="sr-only">{lib.store.name}</span>
    </div>
  );
}
