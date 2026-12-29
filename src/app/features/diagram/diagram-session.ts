import { computed, linkedSignal, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { DdlStatement } from '@diagram/ipc/ddl-statement';
import { SchemaChange } from '@diagram/ipc/schema-change';
import { DiagramTable, SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { TablePosition } from '@diagram/ipc/diagram-layout';
import { appendChange } from '@diagram/changes/append-change';
import { applyPendingChanges } from '@diagram/changes/apply-pending-changes';
import { foreignKeyId } from '@diagram/changes/foreign-key-id';
import { cardHeight } from '@diagram/geometry/card-height';
import { DIAGRAM_METRICS } from '@diagram/geometry/diagram-metrics';
import { fitToView } from '@diagram/geometry/fit-to-view';
import { placeNewCards } from '@diagram/geometry/place-new-cards';
import { routeEdge } from '@diagram/geometry/route-edge';
import { zoomAt } from '@diagram/geometry/zoom-at';
import { DiagramApplyState } from '@diagram/models/diagram-apply-state';
import { DiagramEdge } from '@diagram/models/diagram-edge';
import { DiagramLoadState } from '@diagram/models/diagram-load-state';
import { DiagramSessionContext, LayoutCard } from '@diagram/models/diagram-session-context';
import { PendingView } from '@diagram/models/pending-view';
import { TableBox } from '@diagram/models/table-box';
import { Viewport } from '@diagram/models/viewport';

/** How long after the last move the positions are written. */
const SAVE_DELAY_MS = 500;

/**
 * The state of one diagram tab: the schema as loaded, the schema changes waiting to be applied, where each
 * card is, the viewport, the selection and the filter. Nothing loads until `open()`. Moving cards saves their
 * positions a moment later; tables without a saved position are placed by the automatic layout (all of them
 * the first time).
 *
 * What the diagram shows is the loaded schema with the pending changes laid over it (`applyPendingChanges`).
 * Positions are saved by the name a table had when it was loaded or created, so a pending rename keeps its
 * card in place, and so does discarding it.
 */
export class DiagramSession {
  private readonly loadedState = signal<SchemaDiagram | null>(null);
  private readonly pendingState = signal<readonly SchemaChange[]>([]);
  /** The pending list before each edit, newest last, for Undo. */
  private readonly historyState = signal<readonly (readonly SchemaChange[])[]>([]);
  private readonly applyState = signal<DiagramApplyState>({ kind: 'idle' });
  private readonly loadState = signal<DiagramLoadState>({ kind: 'idle' });
  private readonly positionsState = signal<Readonly<Record<string, TablePosition>>>({});
  private readonly viewportState = signal<Viewport>({ x: 0, y: 0, zoom: 1 });
  private readonly canvasState = signal({ width: 0, height: 0 });
  /** Whether the viewport was set yet; the first loaded diagram is fitted to the canvas. */
  private placed = false;
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  /** Bumped per load, so an answer to a superseded load is dropped. */
  private loads = 0;
  /**
   * Pending changes the database already has, to drop from the list when the next load is in (whichever load
   * that is, if a Refresh supersedes the one after Apply).
   */
  private appliedAwaitingLoad = 0;

  /** The schema changes waiting to be applied, in order. */
  readonly pending = this.pendingState.asReadonly();
  readonly canUndo = computed(() => this.historyState().length > 0);
  /** Whether the pending changes are being applied, or why applying them failed. */
  readonly applying = this.applyState.asReadonly();
  /** Whether the schema can be edited now: not on a read-only connection, and not while applying. */
  readonly editable = computed(
    () => !this.context.readOnly() && this.applyState().kind !== 'applying',
  );
  /** The loaded diagram with the pending changes laid over it, and what each change touched. */
  readonly view = computed<PendingView | null>(() => {
    const loaded = this.loadedState();
    return loaded === null ? null : applyPendingChanges(loaded, this.pendingState());
  });
  /** The diagram as shown: as loaded, with the pending changes applied. */
  readonly diagram = computed(() => this.view()?.diagram ?? null);
  readonly status = this.loadState.asReadonly();
  readonly positions = this.positionsState.asReadonly();
  readonly viewport = this.viewportState.asReadonly();
  /** The canvas's size in pixels, as it last measured itself. */
  readonly canvasSize = this.canvasState.asReadonly();
  /** The table whose card is selected. */
  readonly selected = signal<string | null>(null);
  /** Text that highlights the tables whose name contains it. */
  readonly filter = signal('');
  /** Shows only key columns (primary and foreign), for large schemas. */
  readonly keysOnly = signal(false);

  readonly tables = computed(() => this.diagram()?.tables ?? []);

  /** The column rows each card shows, by table. */
  readonly visibleColumns = computed(() => {
    const keysOnly = this.keysOnly();
    const foreign = this.foreignColumns();
    return new Map(
      this.tables().map((table) => [
        table.name,
        keysOnly
          ? table.columns.filter(
              (column) => column.isPrimaryKey || foreign.get(table.name)?.has(column.name),
            )
          : table.columns,
      ]),
    );
  });

  /**
   * Each card's place and size, for the tables that have a position. A card that did not move or change keeps
   * its box object, so dragging one card leaves the others' boxes, lines and cards as they were.
   */
  private readonly boxState = linkedSignal({
    source: () => ({
      tables: this.tables(),
      positions: this.positionsState(),
      columns: this.visibleColumns(),
    }),
    computation: ({ tables, positions, columns }, previous?: { value: TableBox[] }): TableBox[] => {
      const before = new Map(previous?.value.map((box) => [box.name, box]));
      return tables.flatMap((table) => {
        const at = positions[this.positionKey(table.name)];
        if (at === undefined) {
          return [];
        }
        const box: TableBox = {
          name: table.name,
          x: at.x,
          y: at.y,
          width: DIAGRAM_METRICS.width,
          height: cardHeight(columns.get(table.name)?.length ?? 0),
        };
        const old = before.get(table.name);
        return [old !== undefined && sameBox(old, box) ? old : box];
      });
    },
  });
  readonly boxes = this.boxState.asReadonly();

  /**
   * The foreign keys between tables of this schema, as lines between their cards. A line whose two boxes and
   * columns did not change keeps its route instead of being routed again.
   */
  private readonly routedEdges = linkedSignal({
    source: () => ({
      keys: this.diagram()?.foreignKeys ?? [],
      marks: this.view()?.foreignKeys,
      boxes: this.boxes(),
      columns: this.visibleColumns(),
    }),
    computation: (
      { keys, marks, boxes, columns },
      previous?: { value: RoutedEdge[] },
    ): RoutedEdge[] => {
      const byName = new Map(boxes.map((box) => [box.name, box]));
      const before = new Map(previous?.value.map((routed) => [routed.edge.id, routed]));
      const rowOf = (table: string, column: string | undefined): number =>
        Math.max(0, columns.get(table)?.findIndex((candidate) => candidate.name === column) ?? 0);
      return keys.flatMap((key) => {
        const from = byName.get(key.table);
        const to = byName.get(key.referencedTable);
        if (key.referencedSchema !== this.schema || from === undefined || to === undefined) {
          return [];
        }
        const id = foreignKeyId(key.table, key.name);
        const edge: Omit<DiagramEdge, 'path'> = {
          id,
          mark: marks?.get(id) ?? null,
          name: key.name,
          fromTable: key.table,
          fromColumn: rowOf(key.table, key.columns[0]),
          toTable: key.referencedTable,
          toColumn: rowOf(key.referencedTable, key.referencedColumns[0]),
        };
        const old = before.get(id);
        if (old !== undefined && old.from === from && old.to === to && sameEdge(old.edge, edge)) {
          return [old];
        }
        const path = routeEdge(from, edge.fromColumn, to, edge.toColumn);
        return [{ edge: { ...edge, path }, from, to }];
      });
    },
  });
  readonly edges = computed<DiagramEdge[]>(() => this.routedEdges().map((routed) => routed.edge));

  /** The tables whose name contains the filter, lower-cased; empty while not filtering. */
  readonly matches = computed(() => {
    const needle = this.filter().trim().toLowerCase();
    return needle === ''
      ? new Set<string>()
      : new Set(
          this.tables()
            .filter((table) => table.name.toLowerCase().includes(needle))
            .map((table) => table.name),
        );
  });

  /** The columns of each table that belong to a foreign key it declares. */
  readonly foreignColumns = computed(() => {
    const byTable = new Map<string, Set<string>>();
    for (const key of this.diagram()?.foreignKeys ?? []) {
      const columns = byTable.get(key.table) ?? new Set<string>();
      key.columns.forEach((column) => columns.add(column));
      byTable.set(key.table, columns);
    }
    return byTable;
  });

  constructor(
    readonly schema: string,
    private readonly context: DiagramSessionContext,
  ) {}

  /** Loads the diagram the first time; does nothing once it is loading or loaded. */
  open(): void {
    if (this.loadState().kind === 'idle') {
      void this.load();
    }
  }

  /**
   * Reads the schema and the saved positions again (after Refresh or a statement that changed the schema).
   * Cards keep their positions; new tables are placed under them.
   */
  async load(): Promise<void> {
    await this.reload(0);
  }

  /** Reads the schema again; `applied` pending changes are dropped from the list once it is in. */
  private async reload(applied: number): Promise<void> {
    this.appliedAwaitingLoad += applied;
    const sessionId = this.context.sessionId();
    const connectionId = this.context.connectionId();
    if (sessionId === null || connectionId === null) {
      return;
    }
    const load = ++this.loads;
    if (this.loadedState() === null) {
      this.loadState.set({ kind: 'loading' });
    }
    try {
      const [diagram, saved] = await Promise.all([
        this.context.loadDiagram(sessionId, this.schema),
        this.context
          .loadLayout(connectionId, this.schema)
          .catch(() => ({ positions: {} as Record<string, TablePosition> })),
      ]);
      if (load !== this.loads) {
        return;
      }
      const known = { ...saved.positions, ...this.positionsState() };
      const cards = this.cardsOf(diagram.tables);
      const nothingPlaced = cards.every((card) => known[card.name] === undefined);
      const added = nothingPlaced
        ? await this.context.layout(cards, references(diagram))
        : placeNewCards(cards, known);
      if (load !== this.loads) {
        return;
      }
      // In the same turn, so the diagram never shows an applied change twice.
      this.loadedState.set(diagram);
      this.dropApplied();
      this.positionsState.set(this.onlyShownTables({ ...known, ...added }));
      this.placeMissing();
      this.loadState.set({ kind: 'loaded' });
      const { width, height } = this.canvasState();
      if (!this.placed && width > 0 && height > 0) {
        this.fit();
      }
      if (Object.keys(added).length > 0) {
        this.scheduleSave();
      }
    } catch (failure) {
      if (load === this.loads) {
        this.dropApplied();
        this.loadState.set({ kind: 'failed', error: toIpcError(failure) });
      }
    }
  }

  private dropApplied(): void {
    const applied = this.appliedAwaitingLoad;
    this.appliedAwaitingLoad = 0;
    if (applied > 0) {
      // The lists Undo would go back to include the applied changes.
      this.historyState.set([]);
      this.pendingState.update((pending) => pending.slice(applied));
    }
  }

  /**
   * Adds schema changes to the pending list, each folded into an earlier one when it edits what that one adds
   * (`appendChange`); a new table gets a place under the others. Several changes are one edit, so Undo takes
   * them back together. Ignored while the changes are being applied, and on a read-only connection.
   */
  change(...changes: SchemaChange[]): void {
    if (changes.length === 0 || !this.editable()) {
      return;
    }
    this.applyState.set({ kind: 'idle' });
    const before = this.pendingState();
    this.historyState.update((history) => [...history, before]);
    this.pendingState.set(changes.reduce<SchemaChange[]>(appendChange, [...before]));
    this.placeMissing();
  }

  /** Takes the last edit back: the pending list goes back to what it was before it. */
  undo(): void {
    const history = this.historyState();
    if (history.length === 0 || this.applyState().kind === 'applying') {
      return;
    }
    this.applyState.set({ kind: 'idle' });
    this.historyState.set(history.slice(0, -1));
    this.pendingState.set(history[history.length - 1]);
  }

  /** Forgets every pending change. */
  discard(): void {
    if (this.applyState().kind === 'applying') {
      return;
    }
    this.applyState.set({ kind: 'idle' });
    this.historyState.set([]);
    this.pendingState.set([]);
  }

  /** The DDL the pending changes would run, in order. Rejects with an `IpcError`. */
  async preview(): Promise<DdlStatement[]> {
    const sessionId = this.context.sessionId();
    if (sessionId === null) {
      return [];
    }
    return this.context.previewChanges(sessionId, this.schema, this.pendingState());
  }

  /**
   * Applies the pending changes, then reads the schema again and tells the workspace it changed. When a
   * change fails, the ones the engine kept (MySQL commits each one) leave the pending list and the rest stay,
   * with the reason in `applying`.
   */
  async apply(): Promise<void> {
    const sessionId = this.context.sessionId();
    const changes = this.pendingState();
    if (sessionId === null || changes.length === 0 || this.applyState().kind === 'applying') {
      return;
    }
    this.applyState.set({ kind: 'applying' });
    try {
      await this.context.applyChanges(sessionId, this.schema, changes);
      await this.afterApplied(changes.length);
      this.applyState.set({ kind: 'idle' });
    } catch (failure) {
      const error = toIpcError(failure);
      const applied = error.kind === 'schemaChangeFailed' ? error.applied : 0;
      if (applied > 0) {
        await this.afterApplied(applied);
      }
      this.applyState.set({ kind: 'failed', error });
    }
  }

  /** Once the first `applied` pending changes are in the database: renamed cards keep their place. */
  private async afterApplied(applied: number): Promise<void> {
    const loaded = this.loadedState();
    if (loaded !== null) {
      const renamed = applyPendingChanges(
        loaded,
        this.pendingState().slice(0, applied),
      ).originalNames;
      this.positionsState.update((positions) => {
        const next = { ...positions };
        for (const [name, original] of renamed) {
          const at = positions[original];
          if (at !== undefined) {
            next[name] = at;
          }
        }
        return next;
      });
    }
    await this.reload(applied);
    this.context.schemaChanged(this);
  }

  /** Moves a card to `at` (its top left corner) and saves the positions a moment later. */
  move(table: string, at: TablePosition): void {
    this.positionsState.update((positions) => ({
      ...positions,
      [this.positionKey(table)]: { x: Math.round(at.x), y: Math.round(at.y) },
    }));
    this.scheduleSave();
  }

  /** Lays every card out again with the automatic layout, replacing where the user put them. */
  async arrange(): Promise<void> {
    const diagram = this.diagram();
    if (diagram === null) {
      return;
    }
    const positions = await this.context.layout(this.cardsOf(diagram.tables), references(diagram));
    this.positionsState.set(
      Object.fromEntries(
        Object.entries(positions).map(([name, at]) => [this.positionKey(name), at]),
      ),
    );
    this.scheduleSave();
  }

  setViewport(viewport: Viewport): void {
    this.placed = true;
    this.viewportState.set(viewport);
  }

  /** The canvas's size, as the canvas measures it; the first time a diagram is in, it is fitted. */
  setCanvasSize(width: number, height: number): void {
    this.canvasState.set({ width, height });
    if (!this.placed && this.boxes().length > 0 && width > 0 && height > 0) {
      this.fit();
    }
  }

  /** Zooms by `factor` around canvas point `(x, y)`, the canvas's middle when left out. */
  zoomBy(factor: number, x?: number, y?: number): void {
    const { width, height } = this.canvasState();
    this.setViewport(
      zoomAt(
        this.viewportState(),
        this.viewportState().zoom * factor,
        x ?? width / 2,
        y ?? height / 2,
      ),
    );
  }

  /** Shows every card in the canvas. */
  fit(): void {
    const { width, height } = this.canvasState();
    this.setViewport(fitToView(this.boxes(), width, height));
  }

  /** The name a table's position is saved under: the one it had before a pending rename. */
  private positionKey(table: string): string {
    return this.view()?.originalNames.get(table) ?? table;
  }

  /** Places the tables shown without a position (new ones) under the others, without moving any. */
  private placeMissing(): void {
    const known = this.positionsState();
    const missing = this.tables().filter(
      (table) => known[this.positionKey(table.name)] === undefined,
    );
    if (missing.length === 0) {
      return;
    }
    const added = placeNewCards(
      this.cardsOf(this.tables()).map((card) => ({ ...card, name: this.positionKey(card.name) })),
      known,
    );
    this.positionsState.set({ ...known, ...added });
    this.scheduleSave();
  }

  /** `positions` without the tables the diagram no longer shows. */
  private onlyShownTables(
    positions: Readonly<Record<string, TablePosition>>,
  ): Record<string, TablePosition> {
    const keys = new Set(this.tables().map((table) => this.positionKey(table.name)));
    return Object.fromEntries(Object.entries(positions).filter(([name]) => keys.has(name)));
  }

  /** The cards to lay out, at their full height, so the layout does not depend on Keys Only. */
  private cardsOf(tables: readonly DiagramTable[]): LayoutCard[] {
    return tables.map((table) => ({ name: table.name, height: cardHeight(table.columns.length) }));
  }

  /** Writes a move still waiting for its timer right away; the workspace calls it before it leaves. */
  async flush(): Promise<void> {
    if (this.saveTimer === undefined) {
      return;
    }
    clearTimeout(this.saveTimer);
    this.saveTimer = undefined;
    await this.save();
  }

  private scheduleSave(): void {
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => {
      this.saveTimer = undefined;
      void this.save();
    }, SAVE_DELAY_MS);
  }

  /** A failed write is ignored: the next move writes everything again. */
  private async save(): Promise<void> {
    const connectionId = this.context.connectionId();
    if (connectionId === null) {
      return;
    }
    await this.context
      .saveLayout(connectionId, this.schema, { positions: this.positionsState() })
      .catch(() => undefined);
  }
}

/** Which table references which, for the layout (foreign keys within the schema). */
function references(diagram: SchemaDiagram): { from: string; to: string }[] {
  return diagram.foreignKeys
    .filter((key) => key.referencedSchema === diagram.schema)
    .map((key) => ({ from: key.table, to: key.referencedTable }));
}

/** A line with the two boxes it was routed between. */
type RoutedEdge = { edge: DiagramEdge; from: TableBox; to: TableBox };

function sameBox(a: TableBox, b: TableBox): boolean {
  return a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
}

function sameEdge(a: DiagramEdge, b: Omit<DiagramEdge, 'path'>): boolean {
  return (
    a.mark === b.mark &&
    a.name === b.name &&
    a.fromTable === b.fromTable &&
    a.fromColumn === b.fromColumn &&
    a.toTable === b.toTable &&
    a.toColumn === b.toColumn
  );
}
