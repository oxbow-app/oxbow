import { clampZoom } from '@diagram/geometry/clamp-zoom';
import { Viewport } from '@diagram/models/viewport';

/** `viewport` zoomed to `zoom` (clamped) keeping the diagram point under canvas point `(x, y)` in place. */
export function zoomAt(viewport: Viewport, zoom: number, x: number, y: number): Viewport {
  const next = clampZoom(zoom);
  const scale = next / viewport.zoom;
  return {
    x: x - (x - viewport.x) * scale,
    y: y - (y - viewport.y) * scale,
    zoom: next,
  };
}
