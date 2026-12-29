import { DiagramExportArea } from '@diagram/export/diagram-export-options';
import { DiagramRegion } from '@diagram/export/diagram-region';
import { TableBox } from '@diagram/models/table-box';
import { Viewport } from '@diagram/models/viewport';

/** Room kept around the cards of a whole-diagram export. */
const MARGIN = 24;

/**
 * The part of the diagram an export covers. `all`: the cards' bounding box with a margin. `visible`: what the
 * canvas shows, a `canvas` pixels big window on the diagram at `viewport`. Undefined when there is nothing to
 * draw (no cards, or a canvas without size).
 */
export function exportRegion(
  area: DiagramExportArea,
  boxes: readonly TableBox[],
  viewport: Viewport,
  canvas: { width: number; height: number },
): DiagramRegion | undefined {
  if (area === 'visible') {
    if (canvas.width <= 0 || canvas.height <= 0) {
      return undefined;
    }
    return {
      x: -viewport.x / viewport.zoom,
      y: -viewport.y / viewport.zoom,
      width: canvas.width / viewport.zoom,
      height: canvas.height / viewport.zoom,
    };
  }
  if (boxes.length === 0) {
    return undefined;
  }
  const left = Math.min(...boxes.map((box) => box.x));
  const top = Math.min(...boxes.map((box) => box.y));
  const right = Math.max(...boxes.map((box) => box.x + box.width));
  const bottom = Math.max(...boxes.map((box) => box.y + box.height));
  return {
    x: left - MARGIN,
    y: top - MARGIN,
    width: right - left + 2 * MARGIN,
    height: bottom - top + 2 * MARGIN,
  };
}
