import { DdlStatement } from '@diagram/ipc/ddl-statement';
import { SchemaChange } from '@diagram/ipc/schema-change';
import { DiagramLayout, TablePosition } from '@diagram/ipc/diagram-layout';
import { SchemaDiagram } from '@diagram/ipc/schema-diagram';

/** What a diagram session needs from the workspace; `DiagramSessionsService` passes it in. */
export type DiagramSessionContext = {
  loadDiagram(sessionId: string, schema: string): Promise<SchemaDiagram>;
  loadLayout(connectionId: string, schema: string): Promise<DiagramLayout>;
  saveLayout(connectionId: string, schema: string, layout: DiagramLayout): Promise<void>;
  previewChanges(
    sessionId: string,
    schema: string,
    changes: readonly SchemaChange[],
  ): Promise<DdlStatement[]>;
  applyChanges(sessionId: string, schema: string, changes: readonly SchemaChange[]): Promise<void>;
  /**
   * Tells the workspace this session changed the schema (and loaded it again), so the sidebar and the
   * autocompletion load it too.
   */
  schemaChanged(session: object): void;
  /** The backend session to read on; null once the window disconnected. */
  sessionId(): string | null;
  /**
   * The connection the layout is saved for: the one the window was on when the tab opened, so a write that
   * waits for its timer never lands on the next connection.
   */
  connectionId(): string | null;
  /** Whether the connection is read only: the diagram then shows the schema without editing it. */
  readOnly(): boolean;
  /** Lays out every card; the dagre wrapper in the app, a stub in tests. */
  layout(
    cards: readonly LayoutCard[],
    references: readonly { from: string; to: string }[],
  ): Promise<Record<string, TablePosition>>;
};

/** A card the layout places: its table and height (every card has the same width). */
export type LayoutCard = { name: string; height: number };
