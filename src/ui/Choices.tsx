// SPDX-License-Identifier: AGPL-3.0-only
import { Fragment, useMemo, useState, type ReactNode } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { normalize, type Folder } from '../core/model.ts';
import { IconButton } from './common.tsx';

// Resolve paths only for the page being painted. Avoid a full array scan
// at each level when importing a deeply nested directory.
export function useFolderPath(folders: Folder[]) {
  const index = useMemo(() => new Map(folders.map((f) => [f.id, f])), [folders]);
  return (id: string) => {
    const parts: string[] = [];
    for (let f = index.get(id); f && parts.length < index.size; f = index.get(f.parent))
      parts.push(f.name);
    return parts.reverse().join(' / ');
  };
}

export function Choices<T>({
  items,
  label,
  name,
  limit = 32,
  threshold = limit,
  children,
}: {
  items: readonly T[];
  label: string;
  name: (item: T) => string;
  limit?: number;
  threshold?: number;
  children: (rows: readonly T[]) => ReactNode;
}) {
  const [query, setQuery] = useState('');
  const [cursor, setCursor] = useState(0);
  const search = items.length > threshold;
  const key = search ? normalize(query) : '';
  const matches = useMemo(
    () => (key ? items.filter((item) => normalize(name(item)).includes(key)) : items),
    [key, items, name],
  );
  const pages = Math.ceil(matches.length / limit);
  const page = Math.min(cursor, Math.max(0, pages - 1));
  return (
    <>
      {search && (
        <input
          className="field choice-search"
          placeholder={label}
          aria-label={label}
          value={query}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.nativeEvent.isComposing) e.preventDefault();
          }}
          onChange={(e) => {
            setQuery(e.target.value);
            setCursor(0);
          }}
        />
      )}
      {pages > 1 && (
        <div className="choice-pages">
          <IconButton
            title="上一页"
            icon={ChevronLeft}
            disabled={!page}
            onClick={() => setCursor(page - 1)}
          />
          <small aria-live="polite">
            {page + 1} / {pages}
          </small>
          <IconButton
            title="下一页"
            icon={ChevronRight}
            disabled={page + 1 === pages}
            onClick={() => setCursor(page + 1)}
          />
        </div>
      )}
      {key && !matches.length && (
        <p className="choice-none" role="status">
          没有匹配项
        </p>
      )}
      <Fragment key={page + ':' + key}>
        {children(matches.slice(page * limit, (page + 1) * limit))}
      </Fragment>
    </>
  );
}
