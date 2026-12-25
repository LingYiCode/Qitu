// SPDX-License-Identifier: AGPL-3.0-only
import { useMemo, useState, type DragEvent } from 'react';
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
import { emptyFilters, type Folder, type Scope } from '../core/model.ts';
import { toggleFilterTag, renameFilterTag } from '../core/rules.ts';
import { Group, IconButton, Logo, MenuItem, Popup } from './common.tsx';
import { dragType, nameOf, scopes, useDesk } from './desk.ts';

const navigation = [
  ['all', GalleryHorizontalEnd],
  ['recent', Clock3],
  ['starred', Heart],
  ['loose', Archive],
  ['untagged', Hash],
] as const;

function Folders() {
  const { filters, navigate, lib, summary, show, run } = useDesk();
  const [collapsed, setCollapsed] = useState(new Set<string>());
  const [over, setOver] = useState('');
  const folders = lib.catalog.folders;
  const rows = useMemo(() => {
    const children = new Map<string, Folder[]>();
    for (const f of folders) {
      if (!children.has(f.parent)) children.set(f.parent, []);
      children.get(f.parent)!.push(f);
    }
    const result: { folder: Folder; depth: number; expandable: boolean }[] = [];
    const collect = (id: string, depth: number) => {
      for (const folder of children.get(id) ?? []) {
        result.push({ folder, depth, expandable: children.has(folder.id) });
        if (!collapsed.has(folder.id)) collect(folder.id, depth + 1);
      }
    };
    collect('', 0);
    return result;
  }, [collapsed, folders]);
  function toggle(id: string) {
    const next = new Set(collapsed);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setCollapsed(next);
  }
  function drop(e: DragEvent, folder: Folder) {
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
      tools={
        <IconButton
          title="新建文件夹"
          icon={Plus}
          size={15}
          onClick={() => show({ type: 'folder' })}
        />
      }
    >
      {rows.length === 0 && (
        <button className="nav-placeholder" onClick={() => show({ type: 'folder' })}>
          <FolderPlus size={15} /> 新建文件夹
        </button>
      )}
      {rows.map(({ folder: f, depth, expandable }) => {
        const active = filters.scope === 'folder' && filters.folder === f.id;
        return (
          <div
            className={
              'nav-row' + (active ? ' selected' : '') + (over === f.id ? ' drop-target' : '')
            }
            key={f.id}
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
                onClick={() => toggle(f.id)}
              >
                <ChevronRight size={12} className={collapsed.has(f.id) ? '' : 'turned'} />
              </button>
            )}
            <button
              className="nav-link"
              onClick={() => navigate({ scope: 'folder', folder: f.id })}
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
                      show({ type: 'folder', parent: f.id });
                    }}
                  >
                    新建子文件夹
                  </MenuItem>
                  <MenuItem
                    icon={PencilLine}
                    onClick={() => {
                      close();
                      show({ type: 'folder', folder: f });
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
      })}
    </Group>
  );
}

function SmartFolders() {
  const { lib, filters, activeSmart, navigate, show, run } = useDesk();
  return (
    <Group
      label="智能文件夹"
      tools={
        <IconButton
          title="保存当前筛选"
          size={15}
          icon={Plus}
          onClick={() =>
            show({
              type: 'text',
              title: '保存为智能文件夹',
              placeholder: '智能文件夹名称',
              hint: '自动显示符合当前搜索和筛选条件的素材。',
              submit: (name) => lib.saveSmart(name, filters),
            })
          }
        />
      }
    >
      {lib.catalog.smart.length === 0 && (
        <button
          className="nav-placeholder"
          onClick={() =>
            show({
              type: 'text',
              title: '新建智能文件夹',
              placeholder: '例如，高分素材',
              hint: '先筛选或搜索，再把条件保存为智能文件夹。当前条件也可以直接保存。',
              submit: (name) => lib.saveSmart(name, filters),
            })
          }
        >
          <Sparkles size={15} /> 保存当前筛选
        </button>
      )}
      {lib.catalog.smart.map((s) => (
        <div key={s.id} className={'nav-row' + (activeSmart === s.id ? ' selected' : '')}>
          <button className="nav-link" onClick={() => navigate(s.filters, s.id)}>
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
                    run(lib.removeSmart(s.id), '已移除智能文件夹', true);
                  }}
                >
                  移除智能文件夹
                </MenuItem>
              </>
            )}
          </Popup>
        </div>
      ))}
    </Group>
  );
}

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
            <div className="tag-management">
              <h4>管理标签</h4>
              {tags.map(([tag]) => (
                <div key={tag}>
                  <span>{tag}</span>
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
        </Popup>
      }
    >
      <div className="tag-cloud">
        {tags.slice(0, expanded ? tags.length : 16).map(([name, n]) => {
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
          <button className="quiet-link" onClick={() => setExpanded(!expanded)}>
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
    </Group>
  );
}

export function Sidebar() {
  const { lib, filters, activeSmart, navigate, summary, show, dark, toggleTheme } = useDesk();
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
        <Folders />
        <SmartFolders />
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
