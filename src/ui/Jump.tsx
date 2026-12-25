// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useMemo, useRef, useState } from 'react';
import { FolderClosed, FolderPlus, Layers, Search, Sparkles, Hash } from 'lucide-react';
import { createJumpIndex, destinationKey, destinations, type Destination } from '../core/jump.ts';
import type { Scope } from '../core/model.ts';
import { scopes, useDesk } from './desk.ts';
import { Modal } from './common.tsx';

const icons = { folder: FolderClosed, tag: Hash, smart: Sparkles, scope: Layers };
const labels = { folder: '文件夹', tag: '标签', smart: '智能文件夹', scope: '素材库' };
const history = new WeakMap<object, string[]>();

export function Jump({ assign, close }: { assign?: string[]; close: () => void }) {
  const { lib, summary, navigate, show, run } = useDesk();
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const index = useMemo(
    () => createJumpIndex(destinations(lib.catalog, summary, scopes, !!assign)),
    [lib, summary, assign, lib.catalog.smart],
  );
  const items = useMemo(() => index(query, history.get(lib)), [query, index, lib]);
  const current = Math.min(active, items.length - 1);
  useEffect(() => {
    list.current?.children[current]?.scrollIntoView({ block: 'nearest' });
  }, [current, items]);
  function choose(item: Destination) {
    const key = destinationKey(item);
    history.set(lib, [key, ...(history.get(lib) ?? []).filter((k) => k !== key)].slice(0, 8));
    close();
    if (assign) {
      const tag = item.type === 'tag';
      run(
        tag ? lib.tag(assign, [item.id]) : lib.assign(assign, item.id),
        assign.length + ' 项已' + (tag ? '添加标签' : '加入文件夹') + '「' + item.label + '」',
        true,
      );
    } else if (item.type === 'tag') navigate({ tags: [item.id] });
    else if (item.type === 'folder') navigate({ scope: 'folder', folder: item.id });
    else if (item.type === 'scope') navigate({ scope: item.id as Scope });
    else {
      const smart = lib.catalog.smart.find((f) => f.id === item.id);
      if (smart) navigate(smart.filters, smart.id);
    }
  }
  return (
    <Modal title={assign ? '快速归类 · ' + assign.length + ' 项' : '快速切换'} close={close}>
      <div className="jump">
        <div className="jump-input">
          <Search size={17} />
          <input
            type="text"
            role="combobox"
            aria-label="查找分类"
            aria-expanded
            aria-autocomplete="list"
            aria-controls="jump-list"
            aria-activedescendant={current >= 0 ? 'jump-' + current : undefined}
            placeholder="输入名称、拼音或首字母…"
            spellCheck={false}
            value={query}
            onChange={(e) => {
              setActive(0);
              setQuery(e.target.value);
            }}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing || !items.length) return;
              if (['ArrowDown', 'ArrowUp'].includes(e.key)) {
                e.preventDefault();
                setActive(
                  (current + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length,
                );
              } else if (e.key === 'Enter') {
                e.preventDefault();
                choose(items[current]);
              }
            }}
          />
          <kbd>Esc</kbd>
        </div>
        <div className="jump-list" id="jump-list" role="listbox" aria-label="匹配的分类" ref={list}>
          {items.map((item, i) => {
            const Icon = icons[item.type];
            return (
              <button
                key={destinationKey(item)}
                role="option"
                aria-selected={current === i}
                id={'jump-' + i}
                tabIndex={-1}
                onClick={() => choose(item)}
              >
                <Icon size={16} />
                <span>
                  {item.label}
                  {item.parent && <small>{item.parent}</small>}
                </span>
                <small>
                  {labels[item.type]}
                  {item.count !== undefined ? ' · ' + item.count : ''}
                </small>
              </button>
            );
          })}
        </div>
        {!items.length && <p className="dialog-hint">没有匹配的分类</p>}
        <div className="line jump-footer">
          <span>↑ ↓ 选择　回车确认　# 标签　/ 文件夹</span>
          {assign && (
            <button className="quiet-link" onClick={() => show({ type: 'folder', assign })}>
              <FolderPlus size={15} />
              新建文件夹
            </button>
          )}
        </div>
      </div>
    </Modal>
  );
}
