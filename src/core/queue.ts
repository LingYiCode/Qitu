// SPDX-License-Identifier: AGPL-3.0-only
// A fast scroll can cross hundreds of offscreen cards before a disk finishes its reads.
export class ReadQueue {
  private active = 0;
  private limit: number;
  private pending: (() => void)[] = [];
  constructor(limit = 8) {
    this.limit = limit;
  }
  run<T>(needed: () => boolean, load: () => Promise<T>) {
    return new Promise<T>((resolve, reject) => {
      const start = () => {
        if (!needed()) {
          reject(new DOMException('已离开可见区域', 'AbortError'));
          return;
        }
        this.active++;
        void load()
          .then(resolve, reject)
          .finally(() => {
            this.active--;
            this.next();
          });
      };
      this.pending.push(start);
      this.next();
    });
  }
  private next() {
    while (this.pending.length && this.active < this.limit) this.pending.shift()!();
  }
}
