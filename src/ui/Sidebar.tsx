// SPDX-License-Identifier: AGPL-3.0-only
import {
  memo,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type DragEvent,
  type RefObject,
} from 'react';
import {
  Archive,
  ChevronRight,
  ChevronsUpDown,
  Clock3,
  Ellipsis,
  FolderClosed,
  FolderOpen,
  FolderPlus,
  Heart,
  GalleryHorizontalEnd,
  Keyboard,
  LifeBuoy,
  LibraryBig,
  Moon,
  PencilLine,
  Plus,
  Minus,
  ScanSearch,
  Settings2,
  Sparkles,
  Sun,
  ListFilter,
  Trash2,
  Hash,
  Info,
} from 'lucide-react';
import { emptyFilters, type Folder, type Scope, type SmartFolder } from '../core/model.ts';
import { toggleFilterTag, renameFilterTag } from '../core/rules.ts';
import { Group, IconButton, Logo, MenuItem, Popup } from './common.tsx';
import { dragType, nameOf, scopes, useDesk, type Desk } from './desk.ts';
import { NavRows } from './NavRows.tsx';
import { Choices } from './Choices.tsx';

const navigation = [
  ['all', GalleryHorizontalEnd],
  ['recent', Clock3],
  ['starred', Heart],
  ['loose', Archive],
  ['untagged', Hash],
] as const;

type Navigation = { actions: RefObject<Desk>; selected: string };
type FolderRow = { folder: Folder; depth: number; parentIndex?: number; expandable: boolean };

const Folders = memo(function Folders({
  folders,
  summary,
  actions,
  selected,
}: Navigation & { folders: Folder[]; summary: Desk['summary'] }) {
  const [collapsed, setCollapsed] = useState(new Set<string>());
  const [over, setOver] = useState('');
  const { children, byId } = useMemo(() => {
    const children = new Map<string, Folder[]>();
    const byId = new Map<string, Folder>();
    for (const f of folders) {
      byId.set(f.id, f);
      if (!children.has(f.parent)) children.set(f.parent, []);
      children.get(f.parent)!.push(f);
    }
    return { children, byId };
  }, [folders]);
  // J, the inspector and history can select a descendant in a collapsed branch.
  useLayoutEffect(() => {
    if (!selected) return;
    setCollapsed((old) => {
      if (!old.size) return old;
      const next = new Set(old);
      for (let id = byId.get(selected)?.parent; id; id = byId.get(id)?.parent) next.delete(id);
      return next.size === old.size ? old : next;
    });
  }, [selected, byId]);
  const rows = useMemo(() => {
    const result: FolderRow[] = [];
    const pending: FolderRow[] = [];
    function pushChildren(id: string, depth: number, parentIndex?: number) {
      const group = children.get(id) ?? [];
      for (let i = group.length - 1; i >= 0; i--) {
        const folder = group[i];
        pending.push({ folder, depth, parentIndex, expandable: children.has(folder.id) });
      }
    }
    pushChildren('', 0);
    while (pending.length) {
      const row = pending.pop()!;
      result.push(row);
      if (row.expandable && !collapsed.has(row.folder.id))
        pushChildren(row.folder.id, row.depth + 1, result.length - 1);
    }
    return result;
  }, [collapsed, children]);
  function toggle(id: string) {
    const next = new Set(collapsed);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setCollapsed(next);
  }
  function drop(e: DragEvent, folder: Folder) {
    const { lib, run } = actions.current;
    setOver('');
    const raw = e.dataTransfer.getData(dragType);
    if (!raw) return;
    e.preventDefault();
    e.stopPropagation();
    const ids = raw.split(',').filter((id) => lib.get(id) && !lib.get(id)!.removed);
    if (ids.length) run(lib.assign(ids, folder.id), '已加入「' + folder.name + '」', true);
  }
  return (
    <Group
      label="文件夹"
      reveal={selected}
      tools={
        <IconButton
          title="新建文件夹"
          icon={Plus}
          size={15}
          onClick={() => actions.current.show({ type: 'folder' })}
        />
      }
    >
      {rows.length === 0 && (
        <button
          className="nav-placeholder"
          onClick={() => actions.current.show({ type: 'folder' })}
        >
          <FolderPlus size={15} /> 新建文件夹
        </button>
      )}
      {!!rows.length && (
        <NavRows
          length={rows.length}
          folder={byId.get(selected)}
          selected={selected ? rows.findIndex((row) => row.folder.id === selected) : -1}
          render={(i) => {
            const { folder: f, depth, expandable, parentIndex } = rows[i];
            const active = selected === f.id;
            return (
              <div
                className={
                  'nav-row' + (active ? ' selected' : '') + (over === f.id ? ' drop-target' : '')
                }
                key={f.id}
                role="listitem"
                aria-posinset={i + 1}
                aria-setsize={rows.length}
                data-parent-index={parentIndex}
                data-import-folder={f.id}
                style={{ paddingLeft: Math.min(depth, 5) * 13 }}
                onDragOver={(e) => {
                  if (
                    e.dataTransfer.types.includes(dragType) ||
                    e.dataTransfer.types.includes('Files')
                  ) {
                    e.preventDefault();
                    e.dataTransfer.dropEffect = 'copy';
                    setOver(f.id);
                  }
                }}
                onDragLeave={(e) => {
                  if (!e.currentTarget.contains(e.relatedTarget as Node)) setOver('');
                }}
                onDrop={(e) => drop(e, f)}
              >
                {expandable && (
                  <button
                    className="folder-toggle"
                    aria-label="展开或折叠"
                    aria-expanded={!collapsed.has(f.id)}
                    onClick={() => toggle(f.id)}
                  >
                    <ChevronRight size={12} className={collapsed.has(f.id) ? '' : 'turned'} />
                  </button>
                )}
                <button
                  className="nav-link"
                  aria-current={active ? 'page' : undefined}
                  onClick={() => actions.current.navigate({ scope: 'folder', folder: f.id })}
                  title={f.name}
                >
                  {active ? <FolderOpen size={16} /> : <FolderClosed size={16} />}
                  <span>{f.name}</span>
                  <small>{summary.folders.get(f.id) ?? 0}</small>
                </button>
                <Popup
                  buttonClass="row-tools icon-button"
                  title={'管理 ' + f.name}
                  trigger={<Ellipsis size={16} />}
                >
                  {(close) => (
                    <>
                      <MenuItem
                        icon={FolderPlus}
                        onClick={() => {
                          close();
                          if (collapsed.has(f.id)) toggle(f.id);
                          actions.current.show({ type: 'folder', parent: f.id });
                        }}
                      >
                        新建子文件夹
                      </MenuItem>
                      <MenuItem
                        icon={PencilLine}
                        onClick={() => {
                          close();
                          actions.current.show({ type: 'folder', folder: f });
                        }}
                      >
                        编辑或移动
                      </MenuItem>
                      <hr />
                      <MenuItem
                        danger
                        icon={Trash2}
                        onClick={() => {
                          close();
                          const { lib, show } = actions.current;
                          show({
                            type: 'confirm',
                            title: '移除「' + f.name + '」？',
                            body: '子文件夹及关联的智能文件夹将一并移除，所有原图仍保留在素材库。',
                            action: '移除文件夹',
                            submit: () => lib.removeFolder(f.id),
                          });
                        }}
                      >
                        移除文件夹
                      </MenuItem>
                    </>
                  )}
                </Popup>
              </div>
            );
          }}
        />
      )}
    </Group>
  );
});

const SmartFolders = memo(function SmartFolders({
  actions,
  selected,
  smart,
}: Navigation & { smart: SmartFolder[] }) {
  return (
    <Group
      label="智能文件夹"
      reveal={selected}
      tools={
        <IconButton
          title="保存当前筛选"
          size={15}
          icon={Plus}
          onClick={() => {
            const { show, filters, lib } = actions.current;
            show({
              type: 'text',
              title: '保存为智能文件夹',
              placeholder: '智能文件夹名称',
              hint: '自动显示符合当前搜索和筛选条件的素材。',
              submit: (name) => lib.saveSmart(name, filters),
            });
          }}
        />
      }
    >
      {smart.length === 0 && (
        <button
          className="nav-placeholder"
          onClick={() => {
            const { show, filters, lib } = actions.current;
            show({
              type: 'text',
              title: '新建智能文件夹',
              placeholder: '例如，高分素材',
              hint: '先筛选或搜索，再把条件保存为智能文件夹。当前条件也可以直接保存。',
              submit: (name) => lib.saveSmart(name, filters),
            });
          }}
        >
          <Sparkles size={15} /> 保存当前筛选
        </button>
      )}
      {!!smart.length && (
        <NavRows
          length={smart.length}
          selected={selected ? smart.findIndex((s) => selected === s.id) : -1}
          render={(i) => {
            const s = smart[i];
            return (
              <div
                key={s.id}
                role="listitem"
                aria-posinset={i + 1}
                aria-setsize={smart.length}
                className={'nav-row' + (selected === s.id ? ' selected' : '')}
              >
                <button
                  className="nav-link"
                  aria-current={selected === s.id ? 'page' : undefined}
                  onClick={() => actions.current.navigate(s.filters, s.id)}
                >
                  <Sparkles size={16} />
                  <span>{s.name}</span>
                </button>
                <Popup
                  buttonClass="row-tools icon-button"
                  title={'管理 ' + s.name}
                  trigger={<Ellipsis size={16} />}
                >
                  {(close) => (
                    <>
                      <MenuItem
                        icon={PencilLine}
                        onClick={() => {
                          close();
                          const { show, lib } = actions.current;
                          show({
                            type: 'text',
                            title: '重命名智能文件夹',
                            value: s.name,
                            submit: (name) => lib.saveSmart(name, s.filters, s.id),
                          });
                        }}
                      >
                        重命名
                      </MenuItem>
                      <MenuItem
                        icon={Settings2}
                        onClick={() => {
                          close();
                          const { run, lib, filters } = actions.current;
                          run(lib.saveSmart(s.name, filters, s.id), '已更新筛选条件', true);
                        }}
                      >
                        改用当前条件
                      </MenuItem>
                      <MenuItem
                        danger
                        icon={Trash2}
                        onClick={() => {
                          close();
                          const { run, lib } = actions.current;
                          run(lib.removeSmart(s.id), '已移除智能文件夹', true);
                        }}
                      >
                        移除智能文件夹
                      </MenuItem>
                    </>
                  )}
                </Popup>
              </div>
            );
          }}
        />
      )}
    </Group>
  );
});

const tagName = ([name]: [string, number]) => name;

function TagGroup() {
  const { summary, filters, filter, lib, show, run } = useDesk();
  const [expanded, setExpanded] = useState(false);
  const [over, setOver] = useState('');
  const tags = useMemo(() => [...summary.tags.entries()].sort((a, b) => b[1] - a[1]), [summary]);
  if (!tags.length) return null;
  return (
    <Group
      label={'标签 · ' + tags.length}
      tools={
        <Popup title="管理标签" trigger={<ListFilter size={15} />} width={230}>
          {(close) => (
            <>
              <h4>管理标签</h4>
              <Choices items={tags} name={tagName} label="查找要管理的标签" limit={24}>
                {(page) => (
                  <div className="tag-management">
                    {page.map(([tag]) => (
                      <div key={tag}>
                        <span title={tag}>{tag}</span>
                        <IconButton
                          icon={PencilLine}
                          title={'重命名 ' + tag}
                          size={14}
                          onClick={() => {
                            close();
                            show({
                              type: 'text',
                              title: '重命名标签',
                              value: tag,
                              submit: async (name) => {
                                await lib.modifyTag(tag, name);
                                if (filters.tags.includes(tag) || filters.omitTags?.includes(tag))
                                  filter(renameFilterTag(filters, tag, name));
                              },
                            });
                          }}
                        />
                        <IconButton
                          icon={Trash2}
                          title={'删除 ' + tag}
                          size={14}
                          onClick={() => {
                            close();
                            show({
                              type: 'confirm',
                              title: '删除标签？',
                              body: '从所有素材移除「' + tag + '」。',
                              action: '删除标签',
                              submit: async () => {
                                await lib.modifyTag(tag, '');
                                filter(renameFilterTag(filters, tag, ''));
                              },
                            });
                          }}
                        />
                      </div>
                    ))}
                  </div>
                )}
              </Choices>
            </>
          )}
        </Popup>
      }
    >
      <Choices items={expanded ? tags : tags.slice(0, 16)} name={tagName} label="查找侧栏标签">
        {(page) => (
          <div className="tag-cloud">
            {page.map(([name, n]) => {
              const on = filters.tags.includes(name);
              const exclude = filters.omitTags?.includes(name);
              return (
                <button
                  className={
                    'tag' +
                    (on ? ' active' : exclude ? ' excluded' : '') +
                    (over === name ? ' drop-target' : '')
                  }
                  key={name}
                  data-import-tag={name}
                  onDragOver={(e) => {
                    if (
                      e.dataTransfer.types.includes(dragType) ||
                      e.dataTransfer.types.includes('Files')
                    ) {
                      e.preventDefault();
                      e.dataTransfer.dropEffect = 'copy';
                      setOver(name);
                    }
                  }}
                  onDragLeave={() => setOver('')}
                  onDrop={(e) => {
                    setOver('');
                    const raw = e.dataTransfer.getData(dragType);
                    if (!raw) return;
                    e.preventDefault();
                    e.stopPropagation();
                    const ids = raw.split(',').filter((id) => lib.get(id) && !lib.get(id)!.removed);
                    if (ids.length) run(lib.tag(ids, [name]), '已添加「' + name + '」标签', true);
                  }}
                  title={name + ' · ' + n + ' 项 · 右键排除'}
                  aria-pressed={on || !!exclude}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    filter(toggleFilterTag(filters, name, true));
                  }}
                  onClick={() => filter(toggleFilterTag(filters, name))}
                >
                  {exclude && <Minus size={12} />}
                  {name}
                </button>
              );
            })}
            {tags.length > 16 && (
              <button
                className="quiet-link"
                aria-expanded={expanded}
                aria-label={expanded ? '收起标签' : '展开标签'}
                onClick={() => setExpanded(!expanded)}
              >
                {expanded ? (
                  '收起'
                ) : (
                  <>
                    <Plus size={12} />
                    {tags.length - 16}
                  </>
                )}
              </button>
            )}
          </div>
        )}
      </Choices>
    </Group>
  );
}

export function Sidebar() {
  const desk = useDesk();
  const { lib, filters, activeSmart, navigate, summary, show, dark, toggleTheme } = desk;
  // Workspace commands capture current filters and mobile layout. Refresh
  // them for event handlers without repainting the trees on each keystroke.
  const actions = useRef(desk);
  useLayoutEffect(() => {
    actions.current = desk;
  });
  const active = (name: Scope) => !activeSmart && filters.scope === name;
  return (
    <aside className="sidebar">
      <div className="brand">
        <Logo />
        <strong>栖图</strong>
        <span>Qitu</span>
      </div>
      <button
        className="library-button"
        title="切换或备份素材库"
        onClick={() => show({ type: 'library' })}
      >
        <LibraryBig size={19} />
        <span>
          <b>{lib.store.name}</b>
          <small>{nameOf(lib.store.kind)}</small>
        </span>
        <ChevronsUpDown size={15} />
      </button>
      <nav aria-label="素材库导航">
        {navigation.map(([key, Icon]) => (
          <button
            key={key}
            className={'nav-link' + (active(key) ? ' selected' : '')}
            onClick={() => navigate({ scope: key })}
          >
            <Icon size={17} />
            <span>{scopes[key]}</span>
            <small>{key === 'all' ? summary.total : summary[key]}</small>
          </button>
        ))}
        <button className="nav-link" onClick={() => show({ type: 'scan' })}>
          <ScanSearch size={17} />
          <span>相似图查重</span>
        </button>
        <Folders
          actions={actions}
          folders={lib.catalog.folders}
          summary={summary}
          selected={!activeSmart && filters.scope === 'folder' ? filters.folder : ''}
        />
        <SmartFolders actions={actions} smart={lib.catalog.smart} selected={activeSmart} />
        <TagGroup />
      </nav>
      <div className="sidebar-bottom">
        <button
          className={'nav-link' + (active('trash') ? ' selected' : '')}
          onClick={() => navigate({ ...emptyFilters, scope: 'trash' })}
        >
          <Trash2 size={16} />
          <span>{scopes.trash}</span>
          <small>{summary.trash}</small>
        </button>
        <div className="utility-row">
          <IconButton
            title={dark ? '切换到浅色' : '切换到深色'}
            icon={dark ? Sun : Moon}
            onClick={toggleTheme}
          />
          <IconButton icon={Keyboard} title="快捷键" onClick={() => show({ type: 'keys' })} />
          <Popup title="帮助与设置" trigger={<LifeBuoy size={17} />} width={212}>
            {(close) => (
              <>
                <MenuItem
                  icon={LibraryBig}
                  onClick={() => {
                    close();
                    show({ type: 'library' });
                  }}
                >
                  管理素材库
                </MenuItem>
                <MenuItem
                  icon={Keyboard}
                  shortcut="?"
                  onClick={() => {
                    close();
                    show({ type: 'keys' });
                  }}
                >
                  键盘快捷键
                </MenuItem>
                <MenuItem
                  icon={Info}
                  onClick={() => {
                    close();
                    show({ type: 'about' });
                  }}
                >
                  关于、源码与许可
                </MenuItem>
              </>
            )}
          </Popup>
          <button className="license-link" onClick={() => show({ type: 'about' })}>
            AGPLv3
          </button>
        </div>
      </div>
    </aside>
  );
}
