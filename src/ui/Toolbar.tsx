// SPDX-License-Identifier: AGPL-3.0-only
import { useState, type CSSProperties, type RefObject } from 'react';
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  BookmarkPlus,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Columns3,
  FolderSearch,
  FolderOpen,
  FolderInput,
  Grid2X2,
  ImagePlus,
  List,
  Minus,
  PanelsTopLeft,
  PanelLeft,
  PanelRight,
  Plus,
  Search,
  SlidersHorizontal,
  Trash2,
  X,
  Check,
  Pipette,
} from 'lucide-react';
import { emptyFilters, folderPath, type Filters, type Shape, type SortKey } from '../core/model.ts';
import { fieldLabels, toggleFilterTag, type SearchField } from '../core/rules.ts';
import type { View } from '../core/layout.ts';
import type { Order } from '../core/search.ts';
import { useDesk, scopes } from './desk.ts';
import { IconButton, MenuItem, Popup, Rating } from './common.tsx';

const swatches = [
  '#ed3845',
  '#f58827',
  '#f9ce38',
  '#84c34d',
  '#23ac94',
  '#2d9edd',
  '#405de8',
  '#9557cd',
  '#e661a7',
  '#a4765c',
  '#16181e',
  '#86888e',
  '#ffffff',
];
const shapes: Record<Shape, string> = {
  '': '全部',
  landscape: '横向',
  portrait: '纵向',
  square: '方形',
  wide: '宽幅',
};
const sortLabels: Record<SortKey, string> = {
  created: '添加时间',
  modified: '修改时间',
  name: '名称',
  size: '文件大小',
  rating: '评分',
  area: '像素面积',
};
const modes = [
  ['grid', Grid2X2, '网格'],
  ['justified', PanelsTopLeft, '自适应'],
  ['masonry', Columns3, '瀑布流'],
  ['list', List, '列表'],
] as const;

function filterTokens(filters: Filters) {
  const f = filters;
  const pairs: [string, Partial<Filters>][] = [];
  if (f.direct && f.scope === 'folder') pairs.push(['仅当前文件夹', { direct: false }]);
  if (f.rules?.length)
    pairs.push([
      (f.match === 'any' ? '任意' : '全部') + ' ' + f.rules.length + ' 条规则',
      { rules: [], match: 'all' },
    ]);
  if (f.similar) pairs.push(['相似素材', { similar: '' }]);
  if (f.ext)
    pairs.push([
      f.ext === 'video' ? '视频' : f.ext === 'image' ? '图片' : f.ext.toUpperCase(),
      { ext: '' },
    ]);
  if (f.shape) pairs.push([shapes[f.shape], { shape: '' }]);
  if (f.rating) pairs.push([f.rating + ' 星及以上', { rating: 0 }]);
  if (f.minWidth) pairs.push(['宽 ≥ ' + f.minWidth, { minWidth: 0 }]);
  if (f.minHeight) pairs.push(['高 ≥ ' + f.minHeight, { minHeight: 0 }]);
  if (f.color) pairs.push([f.color.toUpperCase(), { color: '' }]);
  const mode = f.tagMode === 'any' ? '任一 ' : f.tagMode === 'exact' ? '恰好 ' : '';
  for (const tag of f.tags) pairs.push([mode + '# ' + tag, toggleFilterTag(f, tag)]);
  for (const tag of f.omitTags ?? []) pairs.push(['排除 # ' + tag, toggleFilterTag(f, tag, true)]);
  return pairs;
}
function FilterPanel({ close }: { close: () => void }) {
  const { summary, filters: f, filter, show, items, lib } = useDesk();
  const [exclude, setExclude] = useState(false);
  const [tagInput, setTagInput] = useState('');
  const tags = [...summary.tags.keys()]
    .filter((t) => t.toLowerCase().includes(tagInput.toLowerCase()))
    .slice(0, 30);
  return (
    <div className="filter-panel">
      <div className="line">
        <b>筛选素材</b>
        <button
          className="quiet-link"
          onClick={() =>
            filter({
              ...emptyFilters,
              scope: f.scope,
              folder: f.folder,
              text: f.text,
              field: f.field,
            })
          }
        >
          重置
        </button>
      </div>
      {f.scope === 'folder' && (
        <label className="direct-only">
          <input
            type="checkbox"
            checked={!!f.direct}
            onChange={(e) => filter({ direct: e.target.checked })}
          />
          仅当前文件夹，不含子文件夹
        </label>
      )}
      <h4>主色调</h4>
      <div className="swatches">
        {swatches.map((hex) => (
          <button
            key={hex}
            style={{ background: hex }}
            title={hex}
            aria-label={hex}
            className={f.color === hex ? 'on' : ''}
            onClick={() => filter({ color: f.color === hex ? '' : hex })}
          >
            {f.color === hex && <Check size={13} />}
          </button>
        ))}
        <label className="picker" title="自定义颜色">
          <Pipette size={13} />
          <input
            type="color"
            value={f.color || '#6979f5'}
            onChange={(e) => filter({ color: e.target.value })}
          />
        </label>
      </div>
      {!!f.color && (
        <label className="range-line">
          色差范围
          <input
            type="range"
            min="2"
            max="40"
            value={f.tolerance}
            onChange={(e) => filter({ tolerance: Number(e.target.value) })}
          />
          <span>{f.tolerance}</span>
        </label>
      )}
      <h4>画面比例</h4>
      <div className="segmented ratios">
        {Object.entries(shapes).map(([key, name]) => (
          <button
            key={key}
            className={key === f.shape ? 'active' : ''}
            onClick={() => filter({ shape: key as Shape })}
          >
            {name}
          </button>
        ))}
      </div>
      <div className="filter-grid">
        <div>
          <h4>格式</h4>
          <select className="field" value={f.ext} onChange={(e) => filter({ ext: e.target.value })}>
            <option value="">所有格式</option>
            <option value="image">所有图片</option>
            <option value="video">所有视频</option>
            {[...summary.formats.keys()].sort().map((ext) => (
              <option key={ext} value={ext}>
                {ext.toUpperCase()}
              </option>
            ))}
          </select>
        </div>
        <div>
          <h4>最低评分</h4>
          <Rating value={f.rating} set={(rating) => filter({ rating })} />
        </div>
        <div>
          <h4>最小宽度</h4>
          <input
            className="field"
            type="number"
            min="0"
            placeholder="宽度 px"
            value={f.minWidth || ''}
            onChange={(e) => filter({ minWidth: Math.max(0, Number(e.target.value)) })}
          />
        </div>
        <div>
          <h4>最小高度</h4>
          <input
            className="field"
            type="number"
            min="0"
            placeholder="高度 px"
            value={f.minHeight || ''}
            onChange={(e) => filter({ minHeight: Math.max(0, Number(e.target.value)) })}
          />
        </div>
      </div>
      {summary.tags.size > 0 && (
        <>
          <div className="line tag-controls">
            <div className="segmented">
              <button
                aria-pressed={!exclude}
                className={!exclude ? 'active' : ''}
                onClick={() => setExclude(false)}
              >
                包含
              </button>
              <button
                aria-pressed={exclude}
                className={exclude ? 'active' : ''}
                onClick={() => setExclude(true)}
              >
                排除
              </button>
            </div>
            <select
              className="field"
              aria-label="标签匹配方式"
              value={f.tagMode ?? 'all'}
              onChange={(e) => filter({ tagMode: e.target.value as Filters['tagMode'] })}
            >
              <option value="all">全部所选标签</option>
              <option value="any">任一所选标签</option>
              <option value="exact">恰好这些标签</option>
            </select>
          </div>
          {summary.tags.size > 10 && (
            <input
              className="field"
              placeholder="查找标签"
              value={tagInput}
              onChange={(e) => setTagInput(e.target.value)}
            />
          )}
          <div className="tag-cloud">
            {tags.map((t) => (
              <button
                className={
                  'tag' +
                  (f.tags.includes(t) ? ' active' : f.omitTags?.includes(t) ? ' excluded' : '')
                }
                key={t}
                title={t + ' · 右键排除'}
                aria-pressed={f.tags.includes(t) || !!f.omitTags?.includes(t)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  filter(toggleFilterTag(f, t, true));
                }}
                onClick={() => filter(toggleFilterTag(f, t, exclude))}
              >
                {f.omitTags?.includes(t) && <Minus size={12} />}
                {t}
              </button>
            ))}
          </div>
        </>
      )}
      <button
        className="advanced-link"
        onClick={() => {
          close();
          show({ type: 'rules' });
        }}
      >
        <SlidersHorizontal size={14} />
        <span>高级筛选</span>
        <small>{f.rules?.length ? f.rules.length + ' 条规则' : '名称、日期、大小等'}</small>
        <ChevronRight size={14} />
      </button>
      <div className="filter-end">
        <button
          className="quiet-link"
          onClick={() => {
            close();
            show({
              type: 'text',
              title: '保存为智能文件夹',
              placeholder: '输入名称',
              submit: (name) => lib.saveSmart(name, f),
            });
          }}
        >
          <BookmarkPlus size={15} />
          保存条件
        </button>
        <button className="btn primary compact" onClick={close}>
          查看 {items.length.toLocaleString()} 项
        </button>
      </div>
    </div>
  );
}
export function FilterChips() {
  const { filters, filter, show } = useDesk();
  const chips = filterTokens(filters);
  if (!chips.length) return null;
  return (
    <div className="filter-chips">
      {!!filters.rules?.length && (
        <button className="quiet-link" onClick={() => show({ type: 'rules' })}>
          <SlidersHorizontal size={14} />
          编辑规则
        </button>
      )}
      {chips.map(([label, reset], i) => (
        <button key={i} className="chip" onClick={() => filter(reset)}>
          {reset.color !== undefined && <i style={{ background: filters.color }} />}
          {label}
          <X size={12} />
        </button>
      ))}
      <button
        className="quiet-link"
        onClick={() =>
          filter({
            ...emptyFilters,
            scope: filters.scope,
            folder: filters.folder,
            text: filters.text,
            field: filters.field,
          })
        }
      >
        清除筛选
      </button>
    </div>
  );
}

type ToolbarProps = {
  compactSearch: boolean;
  sidebar: boolean;
  right: boolean;
  toggleSidebar: () => void;
  toggleRight: () => void;
  back?: () => void;
  forward?: () => void;
  searchRef: RefObject<HTMLInputElement | null>;
  firstResult: (preview: boolean) => void;
};
export function Toolbar({
  compactSearch,
  sidebar,
  right,
  toggleSidebar,
  toggleRight,
  back,
  forward,
  searchRef,
  firstResult,
}: ToolbarProps) {
  const { filters, filter, choose, busy, show, lib } = useDesk();
  const field = filters.field ?? 'all';
  const [recent, setRecent] = useState<{ field: SearchField; text: string }[]>([]);
  function remember() {
    const text = filters.text.trim();
    if (text)
      setRecent((old) =>
        [{ field, text }, ...old.filter((r) => r.field !== field || r.text !== text)].slice(0, 5),
      );
  }
  function selectScope(field: SearchField, text = filters.text) {
    filter({ field, text });
    searchRef.current?.focus();
  }
  return (
    <header className="toolbar">
      <IconButton
        icon={PanelLeft}
        title={sidebar ? '收起侧栏' : '打开侧栏'}
        onClick={toggleSidebar}
      />
      <div className="history-controls">
        <IconButton title="后退" icon={ChevronLeft} disabled={!back} onClick={() => back?.()} />
        <IconButton
          title="前进"
          icon={ChevronRight}
          disabled={!forward}
          onClick={() => forward?.()}
        />
      </div>
      <div className="search">
        <Popup
          title="搜索范围"
          width={245}
          buttonClass={'search-scope' + (field === 'all' ? '' : ' active')}
          trigger={
            <>
              <Search size={15} />
              {field === 'all' ? null : (
                <span>{field === 'marks' ? '标注' : fieldLabels[field]}</span>
              )}
              <ChevronDown size={12} />
            </>
          }
        >
          {(close) => (
            <>
              <MenuItem
                icon={FolderSearch}
                shortcut="J"
                onClick={() => {
                  close();
                  show({ type: 'jump' });
                }}
              >
                快速切换分类
              </MenuItem>
              <hr />
              <h4>搜索范围</h4>
              {Object.entries(fieldLabels).map(([id, label]) => (
                <MenuItem
                  checked={field === id}
                  key={id}
                  onClick={() => {
                    close();
                    selectScope(id as SearchField);
                  }}
                >
                  {label}
                </MenuItem>
              ))}
              <hr />
              {recent.length > 0 && (
                <>
                  <div className="line recent-heading">
                    <h4>最近搜索</h4>
                    <button className="quiet-link" onClick={() => setRecent([])}>
                      清空
                    </button>
                  </div>
                  {recent.map((entry, i) => (
                    <MenuItem
                      key={i}
                      onClick={() => {
                        close();
                        selectScope(entry.field, entry.text);
                      }}
                    >
                      <span className="recent-text">{entry.text}</span>
                      <small>{fieldLabels[entry.field]}</small>
                    </MenuItem>
                  ))}
                  <hr />
                </>
              )}
              <p className="search-guide">
                空格表示同时包含，OR 表示任意匹配。
                <br />
                试试 <b>(山谷 OR 森林) -海报</b>
              </p>
            </>
          )}
        </Popup>
        <input
          type="search"
          ref={searchRef}
          aria-label="搜索素材"
          aria-keyshortcuts="Control+K Meta+K /"
          title="空格组合关键词，OR 匹配任一，减号排除。回车预览，按 ↓ 选中第一项"
          spellCheck={false}
          placeholder={
            compactSearch
              ? field === 'all'
                ? '名称、标签、备注'
                : '关键词'
              : field === 'all'
                ? '搜索名称、标签、备注…'
                : '搜索' + fieldLabels[field] + '…'
          }
          onBlur={remember}
          value={filters.text}
          onChange={(e) => filter({ text: e.target.value })}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === 'Enter' || e.key === 'ArrowDown') {
              e.preventDefault();
              e.stopPropagation();
              remember();
              firstResult(e.key === 'Enter');
              return;
            }
            if (e.key === 'Escape') {
              filter({ text: '' });
              e.currentTarget.blur();
              e.stopPropagation();
            }
          }}
        />
        {filters.text ? (
          <IconButton icon={X} size={14} title="清空搜索" onClick={() => filter({ text: '' })} />
        ) : (
          <kbd>Ctrl K</kbd>
        )}
      </div>
      <button
        title="快速切换 (J)"
        aria-label="快速切换 (J)"
        aria-keyshortcuts="J Control+J Meta+J"
        className="icon-button jump-button"
        onClick={() => show({ type: 'jump' })}
      >
        <FolderSearch size={17} />
        <span>快速切换</span>
        <kbd>J</kbd>
      </button>
      <div className="toolbar-space" />
      <div className="import-button">
        <button
          className="btn primary"
          title="导入文件 (Ctrl+O)"
          onClick={() => choose(false)}
          disabled={busy}
        >
          <Plus size={17} />
          <span>导入</span>
        </button>
        <Popup
          title="更多导入选项"
          trigger={<ChevronDown size={14} />}
          buttonClass="btn primary"
          disabled={busy}
          width={210}
        >
          {(close) => (
            <>
              <MenuItem
                icon={ImagePlus}
                shortcut="Ctrl O"
                onClick={() => {
                  close();
                  choose(false);
                }}
              >
                导入图片或视频
              </MenuItem>
              <MenuItem
                icon={FolderOpen}
                onClick={() => {
                  close();
                  choose(true);
                }}
              >
                导入整个文件夹
              </MenuItem>
              <MenuItem
                icon={FolderInput}
                onClick={() => {
                  close();
                  choose('eagle');
                }}
              >
                从 Eagle 资源库迁入
              </MenuItem>
              <hr />
              <MenuItem
                icon={FolderOpen}
                onClick={() => {
                  close();
                  show({ type: 'library' });
                }}
              >
                切换素材库
              </MenuItem>
            </>
          )}
        </Popup>
      </div>
      <IconButton
        title={right ? '隐藏详情 (I)' : '显示详情 (I)'}
        icon={PanelRight}
        active={right}
        onClick={toggleRight}
      />
      <span className="sr-only">{lib.store.name}</span>
    </header>
  );
}

export function Heading({
  order,
  setOrder,
  view,
  setView,
  labels,
  setLabels,
}: {
  order: Order;
  setOrder: (next: Order) => void;
  view: View;
  setView: (next: View) => void;
  labels: boolean;
  setLabels: (show: boolean) => void;
}) {
  const { lib, filters, items, activeSmart, purge } = useDesk();
  const smart = lib.catalog.smart.find((s) => s.id === activeSmart);
  const title =
    smart?.name ??
    (filters.scope === 'folder'
      ? folderPath(lib.catalog.folders, filters.folder)
      : scopes[filters.scope]);
  const count = filterTokens(filters).length;
  return (
    <div className="heading">
      <h1 title={title}>{title}</h1>
      <span className="item-count">{items.length.toLocaleString()}</span>
      <div className="heading-tools">
        {filters.scope === 'trash' && items.length > 0 && (
          <button className="btn danger compact" onClick={() => purge(items)}>
            <Trash2 size={15} />
            彻底删除结果
          </button>
        )}
        <Popup
          title="筛选"
          buttonClass={'btn subtle' + (count ? ' active' : '')}
          width={348}
          trigger={
            <>
              <SlidersHorizontal size={15} />
              <span>筛选{count ? ' ' + count : ''}</span>
            </>
          }
        >
          {(close) => <FilterPanel close={close} />}
        </Popup>
        <Popup
          title="排序与显示"
          buttonClass="btn subtle"
          trigger={
            <>
              <ArrowUpDown size={15} />
              <span>
                {order.key === 'created' && filters.scope === 'trash'
                  ? '删除时间'
                  : sortLabels[order.key]}
              </span>
              <ChevronDown size={13} />
            </>
          }
        >
          {(close) => (
            <>
              <h4>排序方式</h4>
              {Object.entries(sortLabels).map(([key, label]) => (
                <MenuItem
                  key={key}
                  checked={order.key === key}
                  onClick={() => {
                    setOrder({ key: key as SortKey, desc: key !== 'name' });
                    close();
                  }}
                >
                  {key === 'created' && filters.scope === 'trash' ? '删除时间' : label}
                </MenuItem>
              ))}
              <hr />
              <MenuItem
                icon={ArrowUp}
                checked={!order.desc}
                onClick={() => {
                  setOrder({ ...order, desc: false });
                  close();
                }}
              >
                升序
              </MenuItem>
              <MenuItem
                icon={ArrowDown}
                checked={order.desc}
                onClick={() => {
                  setOrder({ ...order, desc: true });
                  close();
                }}
              >
                降序
              </MenuItem>
              <hr />
              <MenuItem
                checked={labels}
                onClick={() => {
                  setLabels(!labels);
                  close();
                }}
              >
                显示名称和尺寸
              </MenuItem>
            </>
          )}
        </Popup>
        <div
          role="group"
          aria-label="视图布局"
          className="segmented view-mode"
          style={
            {
              '--view': modes.findIndex(([key]) => key === view),
              '--views': modes.length,
            } as CSSProperties
          }
        >
          {modes.map(([key, Icon, name]) => (
            <button
              key={key}
              title={name}
              aria-label={name}
              aria-pressed={view === key}
              className={view === key ? 'active' : ''}
              onClick={() => setView(key)}
            >
              <Icon size={16} />
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
