// SPDX-License-Identifier: AGPL-3.0-only
import { useEffect, useState } from 'react';
import { defaultOrder, type Order, type SearchIndex } from '../core/search.ts';

// Keep the previous gallery usable while the first natural-language sort runs.
export function useOrder(index: SearchIndex, count: number, order: Order) {
  const [disabled, setDisabled] = useState(false);
  const [version, tick] = useState(0);
  const busy = order.key === 'name' && count > 4000 && !disabled && !index.hasNames(order.desc);
  useEffect(() => {
    if (!busy) return;
    let active = true;
    const url = URL.createObjectURL(new Blob([__ORDER_WORKER__], { type: 'text/javascript' }));
    let worker: Worker;
    try {
      worker = new Worker(url);
    } catch {
      setDisabled(true);
      return;
    } finally {
      URL.revokeObjectURL(url);
    }
    index
      .prepareNames(
        order.desc,
        (request) =>
          new Promise<Uint32Array>((resolve, reject) => {
            worker.onmessage = (event) => resolve(event.data);
            worker.onerror = reject;
            worker.postMessage(request, [request.dates.buffer]);
          }),
      )
      .then(() => {
        if (active) tick((n) => n + 1);
      })
      .catch(() => {
        if (active) setDisabled(true);
      })
      .finally(() => worker.terminate());
    return () => {
      active = false;
      worker.terminate();
    };
  }, [busy, index, order.desc, version]);
  return { effective: busy ? defaultOrder : order, sorting: busy };
}
