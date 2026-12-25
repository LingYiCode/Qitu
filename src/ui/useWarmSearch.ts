// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect } from 'react';
import type { Order, SearchIndex } from '../core/search.ts';

// Allow startup, live imports and quick sort changes to settle. Browsers that
// lack an idle queue simply retain the synchronous on-demand search path.
export function useWarmSearch(
  index: SearchIndex,
  order: Order,
  revision: number,
  enabled: boolean,
) {
  useEffect(() => {
    if (!enabled || !index.canWarm || typeof window.requestIdleCallback !== 'function') return;
    let idle: number | undefined;
    function tick(deadline: IdleDeadline) {
      const stop = performance.now() + 3;
      while (deadline.timeRemaining() > 1 && performance.now() < stop) {
        if (index.warm(order)) return;
      }
      idle = window.requestIdleCallback(tick);
    }
    const timer = window.setTimeout(() => {
      idle = window.requestIdleCallback(tick);
    }, 250);
    return () => {
      clearTimeout(timer);
      if (idle !== undefined) window.cancelIdleCallback(idle);
    };
  }, [index, order, revision, enabled]);
}
