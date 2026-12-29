import { DiagramSession } from '@diagram/diagram-session';
import { ImageCard, ImageEdge } from '@diagram/export/diagram-image';

/**
 * What the diagram shows now, as the image draws it: every card with the columns it shows (Keys Only
 * included) and the pending changes' marks, and every foreign key line. Selection and the name filter are
 * left out; they are about the screen, not the schema.
 */
export function cardsAndEdgesOf(session: DiagramSession): {
  cards: ImageCard[];
  edges: ImageEdge[];
} {
  const tables = new Map(session.tables().map((table) => [table.name, table]));
  const columns = session.visibleColumns();
  const foreign = session.foreignColumns();
  const view = session.view();
  const cards = session.boxes().flatMap((box): ImageCard[] => {
    const table = tables.get(box.name);
    if (table === undefined) {
      return [];
    }
    const marks = view?.columns.get(box.name);
    return [
      {
        box,
        mark: view?.tables.get(box.name) ?? null,
        columns: (columns.get(box.name) ?? []).map((column) => ({
          name: column.name,
          dataType: column.dataType,
          isPrimaryKey: column.isPrimaryKey,
          isForeignKey: foreign.get(box.name)?.has(column.name) ?? false,
          nullable: column.nullable,
          mark: marks?.get(column.name) ?? null,
        })),
      },
    ];
  });
  const edges = session.edges().map((edge) => ({ path: edge.path, mark: edge.mark }));
  return { cards, edges };
}
