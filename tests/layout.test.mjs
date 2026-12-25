// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { layout, intersecting, verticalNeighbor, anchoredTop } from '../src/core/layout.ts';

const items = Array.from({ length: 2420 }, (_, i) => ({
  width: i % 12 === 0 ? 20480 : 280 + ((i * 7523) % 1400),
  height: i % 12 === 1 ? 12000 : 300 + ((i * 23) % 1300),
}));
test('justified rows remain aligned, in bounds and selectable across portrait and panoramic images', () => {
  for (const width of [1, 256, 367, 683, 1437, 2560]) {
    for (const size of [110, 190, 360]) {
      const g = layout(items, width, size, 'justified', true);
      let previous;
      for (let i = 0; i < items.length; i++) {
        const t = g.tile(i);
        assert(t.x >= 0 && t.w > 0 && t.x + t.w <= width && t.h > 43);
        if (previous?.y === t.y) {
          assert.equal(previous.x + previous.w + 16, t.x);
          assert.equal(previous.h, t.h);
        } else if (previous) {
          assert.equal(previous.x + previous.w, width);
          assert.equal(t.y, previous.y + previous.h + 16);
          assert.equal(t.x, 0);
        }
        previous = t;
      }
      const tile = g.tile(541);
      assert.deepEqual(
        intersecting(g, { left: tile.x, top: tile.y, width: tile.w, height: tile.h }),
        [541],
      );
      assert.equal(previous.y + previous.h + 16, g.height);
    }
  }
  const single = layout([{ width: 750, height: 1000 }], 1240, 190, 'justified', false);
  assert(single.tile(0).w < 190);
});
test('vertical navigation tracks the nearest column and zoom keeps the image point under the pointer', () => {
  for (const view of ['grid', 'justified', 'masonry', 'list']) {
    const start = layout(items, 1030, 176, view, true);
    const after = layout(items, 1030, 252, view, true);
    for (const index of [68, 104, 210, 665]) {
      const current = start.tile(index);
      for (const direction of [-1, 1]) {
        const j = verticalNeighbor(start, index, direction);
        const candidate = start.tile(j);
        assert.equal(Math.sign(candidate.y - current.y), direction);
        if (view !== 'justified') assert.equal(current.x, candidate.x);
        else {
          const dx = (t) => Math.abs(t.x + t.w / 2 - current.x - current.w / 2);
          for (const other of start.visible(candidate.y, 1))
            if (other.y === candidate.y) assert(dx(other) >= dx(candidate));
        }
      }
      const newTop = anchoredTop(start, after, current.y - 42, 738, -1, {
        index,
        y: 123,
        fraction: 0.4,
      });
      assert(Math.abs(after.tile(index).y + after.tile(index).h * 0.4 - newTop - 123) < 0.00001);
    }
  }
});
