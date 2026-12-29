import { ZOOM_LIMITS } from '@diagram/geometry/zoom-limits';

/** `zoom` kept within the canvas's limits. */
export function clampZoom(zoom: number): number {
  return Math.min(ZOOM_LIMITS.max, Math.max(ZOOM_LIMITS.min, zoom));
}
