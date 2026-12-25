// SPDX-License-Identifier: AGPL-3.0-only
import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from 'react';

const step = 33;
const batch = 6;

// Both folder lists share the native navigation scroller. Keep one batch
// on either side of each visible slice and recalculate only at batch edges.
export function NavRows({
  length,
  selected,
  folder,
  render,
}: {
  length: number;
  selected: number;
  folder?: { id: string; parent: string };
  render: (index: number) => ReactNode;
}) {
  const list = useRef<HTMLDivElement>(null);
  const focus = useRef<number | null>(null);
  const previous = useRef<typeof folder>(undefined);
  const [range, setRange] = useState({ start: 0, end: 30 });
  const virtual = length > 40;
  const start = virtual ? Math.min(length, range.start) : 0;
  const end = virtual ? Math.min(length, range.end) : length;
  const update = useCallback(() => {
    const box = list.current;
    if (!virtual || !box) return;
    const nav = box.closest('nav')!;
    const top = nav.scrollTop - box.offsetTop;
    const clamp = (n: number) => Math.max(0, Math.min(length, n * batch));
    const start = clamp(Math.floor(top / (step * batch)) - 1);
    const end = clamp(Math.ceil((top + nav.clientHeight) / (step * batch)) + 1);
    setRange((old) => (old.start === start && old.end === end ? old : { start, end }));
  }, [virtual, length]);
  useLayoutEffect(() => {
    if (!virtual) return;
    const nav = list.current!.closest('nav')!;
    update();
    const resize = new ResizeObserver(update);
    resize.observe(nav);
    // Folding the preceding group moves this list without resizing it.
    for (const group of nav.querySelectorAll('.nav-group')) resize.observe(group);
    nav.addEventListener('scroll', update, { passive: true });
    return () => {
      resize.disconnect();
      nav.removeEventListener('scroll', update);
    };
  }, [virtual, update]);
  const reveal = useCallback(
    (index: number) => {
      const box = list.current!;
      const nav = box.closest('nav')!;
      const top = box.offsetTop + index * step;
      if (top < nav.scrollTop) nav.scrollTop = top;
      else if (top + step > nav.scrollTop + nav.clientHeight)
        nav.scrollTop = top + step - nav.clientHeight;
      update();
    },
    [update],
  );
  useLayoutEffect(() => {
    // Folding another branch can change the index of a distant selection.
    // Keep the cursor's scroll position unless the target actually changed.
    if (selected >= 0 && (!folder || previous.current !== folder)) reveal(selected);
    previous.current = selected < 0 ? undefined : folder;
  }, [selected, folder, reveal]);

  function focusRow(index: number) {
    const link = list.current!.querySelector<HTMLButtonElement>(
      '[aria-posinset="' + (index + 1) + '"] .nav-link',
    );
    if (link) link.focus({ preventScroll: true });
    focus.current = link ? null : index;
  }
  useLayoutEffect(() => {
    if (focus.current !== null) focusRow(focus.current);
  });
  function key(e: KeyboardEvent<HTMLDivElement>) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.nativeEvent.isComposing) return;
    const row = (e.target as HTMLElement).closest<HTMLElement>('.nav-row');
    if (!row || !list.current?.contains(row)) return;
    let next = Number(row.getAttribute('aria-posinset')) - 1;
    const toggle = row.querySelector<HTMLButtonElement>('.folder-toggle');
    const expanded = toggle?.getAttribute('aria-expanded') === 'true';
    if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = length - 1;
    else if (e.key === 'ArrowUp') next--;
    else if (e.key === 'ArrowDown') next++;
    else if (e.key === 'PageUp' || e.key === 'PageDown') {
      const page = Math.max(1, Math.floor(list.current.closest('nav')!.clientHeight / step));
      next += e.key === 'PageUp' ? -page : page;
    } else if (e.key === 'ArrowRight') {
      if (expanded) next++;
      else toggle?.click();
    } else if (e.key === 'ArrowLeft') {
      if (expanded) toggle?.click();
      else if (row.dataset.parentIndex) next = Number(row.dataset.parentIndex);
    } else return;
    e.preventDefault();
    next = Math.max(0, Math.min(length - 1, next));
    reveal(next);
    focusRow(next);
  }
  return (
    <div
      className="nav-rows"
      ref={list}
      style={{ height: length * step }}
      onKeyDown={key}
      role="list"
    >
      <div role="none" style={{ top: start * step, gridAutoRows: step }}>
        {Array.from({ length: end - start }, (_, i) => render(start + i))}
      </div>
    </div>
  );
}
