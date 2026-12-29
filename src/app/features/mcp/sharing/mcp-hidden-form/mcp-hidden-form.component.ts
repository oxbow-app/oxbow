import {
  Component,
  DestroyRef,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  resource,
  signal,
  untracked,
} from '@angular/core';
import { LucideShieldAlert } from '@lucide/angular';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { McpHiddenObjects } from '@mcp/ipc/mcp-status';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { McpHiddenTableRow } from '@mcp/models/mcp-hidden-table-row';
import { toHiddenSummary } from '@mcp/sharing/to-hidden-summary';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

/**
 * Picks the tables and columns of one connection that agents do not see. It reads the connection's schema through
 * a session of its own, closed when the form goes. Hiding is a convenience; the note says what enforces it.
 */
@Component({
  selector: 'app-mcp-hidden-form',
  imports: [ButtonComponent, ErrorMessageComponent, LucideShieldAlert],
  templateUrl: './mcp-hidden-form.component.html',
  styleUrl: './mcp-hidden-form.component.css',
})
export class McpHiddenFormComponent {
  private readonly sessions = inject(SessionsIpcService);

  readonly connectionId = input.required<string>();
  readonly connectionName = input.required<string>();
  readonly current = input.required<McpHiddenObjects>();
  /** Whether agents already log in as a separate user; the note then asks for grants instead. */
  readonly mcpUser = input<string | null>(null);
  /** Disables Save while the parent stores the choice. */
  readonly busy = input(false);

  readonly saved = output<McpHiddenObjects>();
  readonly cancelled = output<void>();
  /** The user wants the separate read-only user that truly enforces hiding. */
  readonly useDifferentUser = output<void>();

  /**
   * The picks, from what the connection hides when the form opens. Only another connection resets them: the
   * parent's status is read again after any change on the pane, which hands back an equal but new `current`.
   */
  private readonly draft = linkedSignal({
    source: this.connectionId,
    computation: () => untracked(this.current),
  });
  /** `schema.table` of the table whose columns are open, if any. */
  private readonly expanded = signal<string | null>(null);

  private sessionId: string | null = null;
  private destroyed = false;

  private readonly schemaResource = resource({
    params: () => this.connectionId(),
    loader: async ({ params, abortSignal }) => {
      await this.closeSession();
      const sessionId = await this.sessions.open(params);
      // The form went (or moved to another connection) while the session opened: nothing will close it later.
      if (abortSignal.aborted || this.destroyed) {
        await this.sessions.close(sessionId).catch(() => undefined);
        throw abortSignal.reason;
      }
      this.sessionId = sessionId;
      return { sessionId, tree: await this.sessions.loadSchema(sessionId) };
    },
  });

  /**
   * The table whose columns are open, found in the schema alone: reading it from `rows()` made every pick (which
   * changes the draft, and so the rows) load the columns again.
   */
  private readonly expandedTable = computed(
    () => {
      const key = this.expanded();
      const schemas = this.schemaResource.hasValue()
        ? this.schemaResource.value().tree.schemas
        : [];
      for (const schema of schemas) {
        const table = schema.tables.find((candidate) => `${schema.name}.${candidate.name}` === key);
        if (table) {
          return { schema: schema.name, table: table.name };
        }
      }
      return null;
    },
    { equal: (a, b) => a?.schema === b?.schema && a?.table === b?.table },
  );

  private readonly columnsResource = resource({
    params: () => {
      const loaded = this.schemaResource.hasValue() ? this.schemaResource.value() : undefined;
      const table = this.expandedTable();
      return loaded && table ? { sessionId: loaded.sessionId, ...table } : undefined;
    },
    loader: ({ params }) =>
      this.sessions.loadColumns(params.sessionId, params.schema, params.table),
  });

  private readonly loading = computed(() => this.schemaResource.isLoading());
  private readonly loadError = computed(() => {
    const error = this.schemaResource.error();
    return error ? describeIpcError(toIpcError(error)) : null;
  });

  private readonly rows = computed<readonly McpHiddenTableRow[]>(() => {
    const draft = this.draft();
    const schemas = this.schemaResource.hasValue() ? this.schemaResource.value().tree.schemas : [];
    return schemas.flatMap((schema) =>
      schema.tables.map((table) => ({
        key: `${schema.name}.${table.name}`,
        schema: schema.name,
        table: table.name,
        hidden: draft.tables.some(
          (hidden) => hidden.schema === schema.name && hidden.table === table.name,
        ),
        hiddenColumns: draft.columns.filter(
          (hidden) => hidden.schema === schema.name && hidden.table === table.name,
        ).length,
      })),
    );
  });

  /** The open table's columns, with whether each is hidden. */
  private readonly columns = computed(() => {
    const row = this.rows().find((candidate) => candidate.key === this.expanded());
    if (!row) {
      return [];
    }
    const hidden = this.draft().columns;
    const columns = this.columnsResource.hasValue() ? this.columnsResource.value() : [];
    return columns.map((column) => ({
      name: column.name,
      typeName: column.typeName,
      hidden: hidden.some(
        (entry) =>
          entry.schema === row.schema && entry.table === row.table && entry.column === column.name,
      ),
    }));
  });
  private readonly columnsLoading = computed(() => this.columnsResource.isLoading());

  private readonly summary = computed(() => toHiddenSummary(this.draft()) ?? 'Nothing hidden.');

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      this.destroyed = true;
      void this.closeSession();
    });
  }

  private toggleTable(row: McpHiddenTableRow, event: Event): void {
    const hide = (event.target as HTMLInputElement).checked;
    this.draft.update((draft) => {
      const others = draft.tables.filter(
        (table) => table.schema !== row.schema || table.table !== row.table,
      );
      return {
        tables: hide ? [...others, { schema: row.schema, table: row.table }] : others,
        // A table hidden whole hides its columns; the backend drops them too.
        columns: hide
          ? draft.columns.filter(
              (column) => column.schema !== row.schema || column.table !== row.table,
            )
          : draft.columns,
      };
    });
    if (hide && this.expanded() === row.key) {
      this.expanded.set(null);
    }
  }

  private toggleColumn(row: McpHiddenTableRow, column: string, event: Event): void {
    const hide = (event.target as HTMLInputElement).checked;
    this.draft.update((draft) => {
      const others = draft.columns.filter(
        (entry) =>
          entry.schema !== row.schema || entry.table !== row.table || entry.column !== column,
      );
      return {
        tables: draft.tables,
        columns: hide ? [...others, { schema: row.schema, table: row.table, column }] : others,
      };
    });
  }

  private toggleExpanded(row: McpHiddenTableRow): void {
    this.expanded.update((key) => (key === row.key ? null : row.key));
  }

  private save(event: Event): void {
    event.preventDefault();
    this.saved.emit(this.draft());
  }

  private async closeSession(): Promise<void> {
    const sessionId = this.sessionId;
    this.sessionId = null;
    if (sessionId) {
      await this.sessions.close(sessionId).catch(() => undefined);
    }
  }
}
