import { TablePosition } from '@diagram/ipc/diagram-layout';
import { DIAGRAM_METRICS } from '@diagram/geometry/diagram-metrics';
import { LayoutCard } from '@diagram/models/diagram-session-context';

/**
 * Positions for every card, from dagre's layered layout: tables that reference others to the left of them,
 * one column per level. The only place that loads dagre, with a dynamic `import()` so the library is
 * fetched only when a diagram needs a layout.
 */
export async function autoLayout(
  cards: readonly LayoutCard[],
  references: readonly { from: string; to: string }[],
): Promise<Record<string, TablePosition>> {
  const { graphlib, layout } = await import('@dagrejs/dagre');
  const graph = new graphlib.Graph();
  graph.setGraph({
    rankdir: 'LR',
    nodesep: DIAGRAM_METRICS.gap,
    ranksep: DIAGRAM_METRICS.gap * 2,
    marginx: 0,
    marginy: 0,
  });
  graph.setDefaultEdgeLabel(() => ({}));
  for (const card of cards) {
    graph.setNode(card.name, { width: DIAGRAM_METRICS.width, height: card.height });
  }
  for (const { from, to } of references) {
    if (from !== to && graph.hasNode(from) && graph.hasNode(to)) {
      graph.setEdge(to, from);
    }
  }
  layout(graph);
  const positions: Record<string, TablePosition> = {};
  for (const card of cards) {
    const { x = 0, y = 0 } = graph.node(card.name);
    // dagre places centers; cards are drawn from their top left corner.
    positions[card.name] = {
      x: Math.round(x - DIAGRAM_METRICS.width / 2),
      y: Math.round(y - card.height / 2),
    };
  }
  return positions;
}
