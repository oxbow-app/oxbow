import {
  Injectable,
  Signal,
  computed,
  effect,
  inject,
  linkedSignal,
  resource,
  signal,
  untracked,
} from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { SchemaExpansionService } from '@schema/expansion/schema-expansion.service';
import { ColumnsState } from '@schema/models/build-context';
import { SchemaGroup } from '@schema/models/schema-group';
import { SectionState } from '@schema/models/section-state';
import { TableSelection } from '@schema/models/table-selection';
import { TreeNode } from '@schema/models/tree-node-base';
import { describeSchemaError } from '@schema/schema-tree/describe-schema-error';
import { buildTree } from '@schema/tree/build-tree';
import { defaultExpanded } from '@schema/tree/default-expanded';
import { inGroup } from '@schema/tree/in-group';
import { nodeId } from '@schema/tree/node-id';

const NO_IDS: ReadonlySet<string> = new Set();

/**
 * The database structure behind the sidebar's Tables and Views sections: the schema of the bound session,
 * each table's columns (loaded when the table is first expanded), what is expanded and the filter.
 * Provided by the sidebar, so both sections share one load; `bind` hands it the session and the filter.
 */
@Injectable()
export class SchemaBrowserService {
  private readonly ipc = inject(SessionsIpcService);
  private readonly expansion = inject(SchemaExpansionService);
  private readonly changes = inject(SchemaChangesService);

  private readonly sessionSource = signal<Signal<string | null> | null>(null);
  private readonly filterSource = signal<Signal<string> | null>(null);

  readonly sessionId = computed(() => this.sessionSource()?.() ?? null);
  /** Lower-cased, trimmed filter text; empty when not filtering. */
  readonly needle = computed(() => (this.filterSource()?.() ?? '').trim().toLowerCase());

  private readonly schema = resource({
    params: () => this.sessionId() ?? undefined,
    loader: ({ params: sessionId }) => this.ipc.loadSchema(sessionId),
  });

  /** Columns by table id; starts empty again for every session. */
  private readonly columns = linkedSignal<string | null, Readonly<Record<string, ColumnsState>>>({
    source: this.sessionId,
    computation: () => ({}),
  });

  /**
   * The one selected table or view, shared by both sections so only one row is ever selected. Cleared for
   * every session: a table with the same name in another database is another table.
   */
  readonly selectedId = linkedSignal<string | null, string | null>({
    source: this.sessionId,
    computation: () => null,
  });
  readonly isRefreshing = computed(() => this.schema.isLoading());

  private readonly data = computed<SchemaTree | undefined>(() =>
    this.schema.hasValue() ? this.schema.value() : undefined,
  );

  /** The ids the user opened, or the defaults until they touch the tree. */
  private readonly openIds = computed<ReadonlySet<string>>(() => {
    const sessionId = this.sessionId();
    const stored = sessionId === null ? undefined : this.expansion.expandedIds(sessionId);
    if (stored !== undefined) {
      return stored;
    }
    const data = this.data();
    return data === undefined ? NO_IDS : defaultExpanded(data);
  });

  /** Changes whenever the session or the schema does: what per-schema caches (objects) key on. */
  readonly generation = computed(
    () => `${this.sessionId() ?? ''}\u001f${this.changes.generation()}`,
  );
  /** The schemas (or databases) of the loaded structure, in order. */
  readonly schemaNames = computed(() => (this.data()?.schemas ?? []).map((schema) => schema.name));

  /** The schemas with at least one table, in order: the ones the Tables section lists. */
  readonly schemasWithTables = computed(() =>
    (this.data()?.schemas ?? [])
      .filter((schema) => schema.tables.some((table) => table.kind === 'table'))
      .map((schema) => schema.name),
  );

  /** The ids currently open (the user's, or the defaults). */
  readonly expandedIds = this.openIds;

  private readonly tables = computed(() => {
    const index = new Map<string, TableSelection>();
    for (const schema of this.data()?.schemas ?? []) {
      for (const table of schema.tables) {
        index.set(nodeId.table(schema.name, table.name), {
          schema: schema.name,
          table: table.name,
          kind: table.kind,
        });
      }
    }
    return index;
  });

  private readonly context = computed(() => ({
    needle: this.needle(),
    expanded: this.openIds(),
    columns: this.columns(),
  }));

  private readonly rowsByGroup = computed<Record<SchemaGroup, TreeNode[]>>(() => {
    const data = this.data();
    if (data === undefined) {
      return { tables: [], views: [] };
    }
    const context = this.context();
    return { tables: buildTree(data, 'tables', context), views: buildTree(data, 'views', context) };
  });

  readonly tableRows = computed(() => this.rowsByGroup().tables);
  readonly viewRows = computed(() => this.rowsByGroup().views);
  readonly tableCount = computed(() => countMembers(this.tableRows()));
  readonly viewCount = computed(() => countMembers(this.viewRows()));
  /** The counts without the filter, for the "matches/total" a section header shows while filtering. */
  readonly tableTotal = computed(() => this.totalOf('tables'));
  readonly viewTotal = computed(() => this.totalOf('views'));
  readonly filtering = computed(() => this.needle() !== '');
  readonly filterText = computed(() => (this.filterSource()?.() ?? '').trim());

  readonly tablesState = computed(() => this.stateOf('tables', this.tableRows()));
  readonly viewsState = computed(() => this.stateOf('views', this.viewRows()));

  readonly errorMessage = computed(() => {
    const error = this.schema.error();
    return describeSchemaError(error === undefined ? undefined : toIpcError(error.cause ?? error));
  });

  constructor() {
    // A Refresh or a statement that changed the schema: read it again, keeping the tree shown meanwhile.
    this.changes.onChange(() => {
      this.columns.set({});
      this.schema.reload();
    });
    // Expanded tables load their columns, including the ones restored from a previous visit.
    effect(() => {
      const open = this.openIds();
      const loaded = this.columns();
      const missing = [...this.tables().keys()].filter((id) => open.has(id) && !(id in loaded));
      untracked(() => missing.forEach((id) => void this.loadColumns(id)));
    });
  }

  /** Shows the structure of `sessionId`'s database, filtered by `filter`. */
  bind(sessionId: Signal<string | null>, filter: Signal<string>): void {
    this.sessionSource.set(sessionId);
    this.filterSource.set(filter);
  }

  /** The tables (not views) of `schema`, in tree order: where an import can go. */
  tableNamesIn(schema: string): string[] {
    const node = this.data()?.schemas.find((candidate) => candidate.name === schema);
    return (node?.tables ?? [])
      .filter((table) => table.kind === 'table')
      .map((table) => table.name);
  }

  /** The table or view a row id stands for, if it is one. */
  tableOf(id: string): TableSelection | undefined {
    return this.tables().get(id);
  }

  /**
   * Reads the structure again and drops the cached columns and objects, here and in the editor's
   * autocompletion.
   */
  refresh(): void {
    this.changes.notify();
  }

  setExpanded(id: string, expanded: boolean): void {
    const sessionId = this.sessionId();
    if (sessionId === null) {
      return;
    }
    const next = new Set(this.openIds());
    if (expanded) {
      next.add(id);
    } else {
      next.delete(id);
    }
    this.expansion.set(sessionId, next);
  }

  isExpanded(id: string): boolean {
    return this.openIds().has(id);
  }

  async loadColumns(tableId: string): Promise<void> {
    const table = this.tables().get(tableId);
    const sessionId = this.sessionId();
    if (table === undefined || sessionId === null) {
      return;
    }
    const loading: ColumnsState = { status: 'loading' };
    this.columns.update((all) => ({ ...all, [tableId]: loading }));
    const settle = (state: ColumnsState): void => {
      // A refresh or a session switch in the meantime made this answer stale.
      if (this.columns()[tableId] !== loading) {
        return;
      }
      this.columns.update((all) => ({ ...all, [tableId]: state }));
    };
    try {
      const columns = await this.ipc.loadColumns(sessionId, table.schema, table.table);
      settle({ status: 'loaded', columns });
    } catch {
      settle({ status: 'error' });
    }
  }

  /** The section's tables or views without the filter, counted from the structure: no rows are built. */
  private totalOf(group: SchemaGroup): number {
    const isMember = inGroup(group);
    return (this.data()?.schemas ?? []).reduce(
      (total, schema) => total + schema.tables.filter(isMember).length,
      0,
    );
  }

  private stateOf(group: SchemaGroup, rows: TreeNode[]): SectionState {
    if (this.data() === undefined) {
      // No session yet: the connection is still opening.
      return this.schema.isLoading() || this.sessionId() === null ? 'loading' : 'error';
    }
    const total = group === 'tables' ? this.tableTotal() : this.viewTotal();
    if (total === 0) {
      return 'empty';
    }
    return rows.length === 0 ? 'noMatches' : 'ready';
  }
}

/** Tables and views in a section's rows, looking inside schema rows. */
function countMembers(rows: readonly TreeNode[]): number {
  return rows.reduce((total, row) => total + (row.type === 'schema' ? row.count : 1), 0);
}
