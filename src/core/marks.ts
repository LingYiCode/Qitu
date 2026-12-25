// SPDX-License-Identifier: AGPL-3.0-only
import type { Region } from './model.ts';

type Point = { x: number; y: number };
type Bounds = { left: number; top: number; width: number; height: number };
const clamp = (n: number) => Math.min(1, Math.max(0, n));

// Store ratios in the original image's coordinates, independent of display scale.
export function localPoint(x: number, y: number, bounds: Bounds): Point {
  return { x: clamp((x - bounds.left) / bounds.width), y: clamp((y - bounds.top) / bounds.height) };
}
export function regionBetween(start: Point, end: Point): Region {
  return {
    x: Math.min(start.x, end.x),
    y: Math.min(start.y, end.y),
    width: Math.abs(start.x - end.x),
    height: Math.abs(start.y - end.y),
  };
}
export function revealRegion(
  region: Region,
  width: number,
  height: number,
  viewportWidth: number,
  viewportHeight: number,
) {
  const scale = Math.min(
    16,
    (viewportWidth * 0.8) / (region.width * width),
    (viewportHeight * 0.8) / (region.height * height),
  );
  return {
    scale,
    x: (0.5 - region.x - region.width / 2) * width * scale,
    y: (0.5 - region.y - region.height / 2) * height * scale,
  };
}
