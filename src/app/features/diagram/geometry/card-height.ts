import { DIAGRAM_METRICS } from '@diagram/geometry/diagram-metrics';

/** The height of a card that shows `rows` column rows. */
export function cardHeight(rows: number): number {
  return DIAGRAM_METRICS.header + rows * DIAGRAM_METRICS.row + DIAGRAM_METRICS.padding;
}
