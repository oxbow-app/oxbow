import { TablePosition } from '@diagram/ipc/diagram-layout';
import { DIAGRAM_METRICS } from '@diagram/geometry/diagram-metrics';
import { LayoutCard } from '@diagram/models/diagram-session-context';

/** Cards per row when placing new ones. */
const PER_ROW = 4;

/**
 * Positions for the cards that have none, in rows of four under the ones that do, so tables created since
 * the user arranged the diagram show up without moving anything. With no placed cards they start at the
 * origin.
 */
export function placeNewCards(
  cards: readonly LayoutCard[],
  placed: Readonly<Record<string, TablePosition>>,
): Record<string, TablePosition> {
  const heights = new Map(cards.map((card) => [card.name, card.height]));
  const known = Object.entries(placed).filter(([name]) => heights.has(name));
  const left = known.length === 0 ? 0 : Math.min(...known.map(([, at]) => at.x));
  let top =
    known.length === 0
      ? 0
      : Math.max(...known.map(([name, at]) => at.y + (heights.get(name) ?? 0))) +
        DIAGRAM_METRICS.gap * 2;
  const result: Record<string, TablePosition> = {};
  const missing = cards.filter((card) => placed[card.name] === undefined);
  for (let start = 0; start < missing.length; start += PER_ROW) {
    const row = missing.slice(start, start + PER_ROW);
    row.forEach((card, column) => {
      result[card.name] = {
        x: left + column * (DIAGRAM_METRICS.width + DIAGRAM_METRICS.gap),
        y: top,
      };
    });
    top += Math.max(...row.map((card) => card.height)) + DIAGRAM_METRICS.gap;
  }
  return result;
}
