// SPDX-License-Identifier: AGPL-3.0-only
import { sortNames, type SortRequest } from './core/search.ts';
self.onmessage = (event: MessageEvent<SortRequest>) => {
  const order = sortNames(event.data);
  self.postMessage(order, { transfer: [order.buffer] });
};
