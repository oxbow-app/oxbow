import { DIAGRAM_METRICS } from '@diagram/geometry/diagram-metrics';
import { TableBox } from '@diagram/models/table-box';

/** How far an edge leaves a card horizontally before it turns. */
const STUB = 20;

/** The vertical middle of column row `row` of a card. */
function rowY(box: TableBox, row: number): number {
  return box.y + DIAGRAM_METRICS.header + (row + 0.5) * DIAGRAM_METRICS.row;
}

/**
 * The SVG path of a foreign key from row `fromRow` of `from` to row `toRow` of `to`, made of horizontal and
 * vertical runs. It leaves from the side facing the other card; two cards one above the other (their
 * spans overlap) are joined on the right, and so is a table that references itself.
 */
export function routeEdge(from: TableBox, fromRow: number, to: TableBox, toRow: number): string {
  const startY = rowY(from, fromRow);
  const endY = rowY(to, toRow);
  const fromRight = from.x + from.width;
  const toRight = to.x + to.width;
  if (from.name === to.name || (from.x < toRight && to.x < fromRight)) {
    const outer = Math.max(fromRight, toRight) + STUB;
    return `M ${fromRight} ${startY} H ${outer} V ${endY} H ${toRight}`;
  }
  if (toRight <= from.x) {
    const middle = (toRight + from.x) / 2;
    return `M ${from.x} ${startY} H ${middle} V ${endY} H ${toRight}`;
  }
  const middle = (fromRight + to.x) / 2;
  return `M ${fromRight} ${startY} H ${middle} V ${endY} H ${to.x}`;
}
