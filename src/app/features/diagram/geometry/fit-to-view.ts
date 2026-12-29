import { clampZoom } from '@diagram/geometry/clamp-zoom';
import { TableBox } from '@diagram/models/table-box';
import { Viewport } from '@diagram/models/viewport';

/** Room left around the cards when fitting them. */
const MARGIN = 32;

/**
 * The viewport that shows every card inside a `width` × `height` canvas, centered, never zoomed in past
 * 100 %. No cards: the origin at 100 %.
 */
export function fitToView(boxes: readonly TableBox[], width: number, height: number): Viewport {
  if (boxes.length === 0 || width <= 0 || height <= 0) {
    return { x: 0, y: 0, zoom: 1 };
  }
  const left = Math.min(...boxes.map((box) => box.x));
  const top = Math.min(...boxes.map((box) => box.y));
  const right = Math.max(...boxes.map((box) => box.x + box.width));
  const bottom = Math.max(...boxes.map((box) => box.y + box.height));
  const zoom = clampZoom(
    Math.min((width - 2 * MARGIN) / (right - left), (height - 2 * MARGIN) / (bottom - top), 1),
  );
  return {
    x: (width - (right - left) * zoom) / 2 - left * zoom,
    y: (height - (bottom - top) * zoom) / 2 - top * zoom,
    zoom,
  };
}
