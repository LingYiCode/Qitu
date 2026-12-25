// SPDX-License-Identifier: AGPL-3.0-only
export type View = 'grid' | 'justified' | 'masonry' | 'list';
export type Tile = { index: number; x: number; y: number; w: number; h: number };
export interface Layout {
  height: number;
  columns: number;
  variableColumns?: boolean;
  tile: (i: number) => Tile;
  visible: (top: number, height: number) => Tile[];
}

export function layout(
  items: ReadonlyArray<{ width: number; height: number }>,
  width: number,
  size: number,
  view: View,
  labels: boolean,
): Layout {
  width = Math.max(1, width);
  const list = view === 'list',
    gap = list ? 0 : 16;
  const cols = list ? 1 : Math.max(1, Math.floor((width + gap) / (size + gap)));
  const w = (width - (cols - 1) * gap) / cols;
  const extra = labels ? 43 : 0;
  const row = list ? 68 : Math.round(w * 0.78) + extra + gap;
  const overscan = 320;
  const count = items.length;
  if (view === 'justified') return justified(items, width, size, extra, gap, overscan);
  if (view !== 'masonry') {
    const tile = (i: number) => ({
      index: i,
      x: (i % cols) * (w + gap),
      y: Math.floor(i / cols) * row,
      w,
      h: row - gap,
    });
    return {
      height: Math.ceil(count / cols) * row,
      columns: cols,
      tile,
      visible: (top, height) => {
        const from = Math.max(0, Math.floor((top - overscan) / row) * cols);
        const to = Math.min(count, Math.ceil((top + height + overscan) / row) * cols);
        const parts: Tile[] = [];
        for (let i = from; i < to; i++) parts.push(tile(i));
        return parts;
      },
    };
  }
  const heights = new Array<number>(cols).fill(0);
  // Store three integers per image. Allocate tile objects only for requested
  // rows instead of retaining one JavaScript object for every file in the library.
  const tops = new Uint32Array(count);
  const columns = new Uint32Array(count);
  const sizes = new Uint32Array(count);
  let largest = 0;
  for (let i = 0; i < count; i++) {
    let col = 0;
    for (let j = 1; j < cols; j++) if (heights[j] < heights[col]) col = j;
    const ratio = Math.max(0.4, Math.min(1.9, items[i].height / items[i].width));
    const h = Math.round(ratio * w) + extra;
    tops[i] = heights[col];
    columns[i] = col;
    sizes[i] = h;
    heights[col] += h + gap;
    largest = Math.max(largest, h);
  }
  const tile = (index: number) => ({
    index,
    x: columns[index] * (w + gap),
    y: tops[index],
    w,
    h: sizes[index],
  });
  return {
    height: Math.max(...heights),
    columns: cols,
    tile,
    visible: (top, height) => {
      // The shortest column's top is monotonically increasing.
      const start = top - overscan - largest;
      let lo = 0,
        hi = count;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        if (tops[mid] < start) lo = mid + 1;
        else hi = mid;
      }
      const parts: Tile[] = [];
      while (lo < count && tops[lo] <= top + height + overscan) parts.push(tile(lo++));
      return parts;
    },
  };
}

// Pack complete rows edge to edge. The last row never stretches a single
// portrait to fill a wide monitor. Narrow panoramas use contain in the UI.
function justified(
  items: ReadonlyArray<{ width: number; height: number }>,
  width: number,
  size: number,
  extra: number,
  gap: number,
  overscan: number,
): Layout {
  const count = items.length;
  const target = size * 0.88;
  const geometry = new Uint32Array(count * 4);
  const aspect = (i: number) => Math.max(0.44, Math.min(3.4, items[i].width / items[i].height));
  let y = 0,
    largest = 0,
    rows = 0;
  for (let start = 0; start < count; ) {
    let end = start + 1,
      sum = aspect(start);
    while (end < count) {
      const room = width - gap * (end - start - 1);
      const here = room / sum;
      if (here <= target || room <= gap + 1) break;
      const next = aspect(end);
      const withNext = (room - gap) / (sum + next);
      if (withNext < target && target - withNext >= here - target) break;
      sum += next;
      end++;
    }
    const room = width - gap * (end - start - 1);
    const fullHeight = room / sum;
    const height = end === count && fullHeight > target * 1.12 ? target : fullHeight;
    const h = Math.max(1, Math.round(height)) + extra;
    let x = 0;
    for (let i = start; i < end; i++) {
      const left = Math.round(x);
      x += aspect(i) * height;
      geometry[i * 4] = left;
      geometry[i * 4 + 1] = y;
      geometry[i * 4 + 2] = Math.max(1, Math.round(x) - left);
      geometry[i * 4 + 3] = h;
      x += gap;
    }
    y += h + gap;
    largest = Math.max(largest, h);
    rows++;
    start = end;
  }
  const tile = (index: number) => ({
    index,
    x: geometry[index * 4],
    y: geometry[index * 4 + 1],
    w: geometry[index * 4 + 2],
    h: geometry[index * 4 + 3],
  });
  return {
    height: y,
    columns: rows ? Math.round(count / rows) : 1,
    variableColumns: true,
    tile,
    visible(top, height) {
      let lo = 0,
        hi = count;
      const first = top - overscan - largest;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        if (geometry[mid * 4 + 1] < first) lo = mid + 1;
        else hi = mid;
      }
      const parts: Tile[] = [];
      while (lo < count && geometry[lo * 4 + 1] <= top + height + overscan) {
        const t = tile(lo++);
        if (t.y + t.h >= top - overscan) parts.push(t);
      }
      return parts;
    },
  };
}

// Arrows follow the card above/below the cursor, even in variable-width rows.
export function verticalNeighbor(grid: Layout, index: number, direction: -1 | 1) {
  const current = grid.tile(index);
  const cx = current.x + current.w / 2;
  let best = index,
    distance = Infinity,
    offset = Infinity;
  const edge = direction === 1 ? current.y + current.h : current.y;
  for (const t of grid.visible(Math.max(0, edge - 2), 4)) {
    if (!grid.variableColumns && t.x !== current.x) continue;
    const d = direction === 1 ? t.y - edge : edge - t.y - t.h;
    if (d < 0 || d > distance) continue;
    const dx = Math.abs(t.x + t.w / 2 - cx);
    if (d < distance || dx < offset) {
      best = t.index;
      distance = d;
      offset = dx;
    }
  }
  return best;
}

export type Rect = { left: number; top: number; width: number; height: number };
export function intersecting(grid: Layout, rect: Rect) {
  const right = rect.left + rect.width,
    bottom = rect.top + rect.height;
  if (rect.width <= 0 || rect.height <= 0) return [];
  return grid
    .visible(rect.top, rect.height)
    .filter((t) => t.x < right && t.x + t.w > rect.left && t.y < bottom && t.y + t.h > rect.top)
    .map((t) => t.index);
}
export function anchoredTop(
  before: Layout,
  after: Layout,
  top: number,
  height: number,
  focus = -1,
  pointer?: { index: number; y: number; fraction: number },
) {
  if (pointer) {
    const t = after.tile(pointer.index);
    return Math.max(0, Math.min(after.height - height, t.y + pointer.fraction * t.h - pointer.y));
  }
  if (!top) return 0;
  const visible = before.visible(top, height).filter((t) => t.y + t.h > top && t.y < top + height);
  const anchor =
    visible.find((t) => t.index === focus) ?? visible.find((t) => t.y >= top) ?? visible[0];
  if (!anchor) return top;
  const next = after.tile(anchor.index);
  return Math.max(0, Math.min(after.height - height, next.y - (anchor.y - top)));
}
