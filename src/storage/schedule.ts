// SPDX-License-Identifier: AGPL-3.0-only
type Scheduler = { postTask?: (callback: () => void) => Promise<void> };
export function yieldToBrowser() {
  const scheduler = (globalThis as { scheduler?: Scheduler }).scheduler;
  return scheduler?.postTask?.(() => {}) ?? new Promise<void>((resolve) => setTimeout(resolve, 0));
}
