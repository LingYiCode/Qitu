// SPDX-License-Identifier: AGPL-3.0-only
export function yieldToBrowser() {
  return new Promise<void>((resolve) => setTimeout(resolve, 0));
}
