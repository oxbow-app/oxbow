import { TableKind } from '@core/ipc/common/table-kind';
import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { RoutineInfo } from '@schema/ipc/schema-objects';
import { SavedQuery } from '@queries/ipc/saved-query';
import { WorkspaceTab } from '@tabs/models/workspace-tab';
import { tableTabId } from '@tabs/table-tab-id';
import { OpenAnythingItem } from '@open-anything/models/open-anything-item';

/** What Open Anything searches, all of the window's connection. */
export type ItemSources = {
  tabs: readonly WorkspaceTab[];
  queries: readonly SavedQuery[];
  /** Undefined while the schema loads, or when it could not be read. */
  tree: SchemaTree | undefined;
  /** The functions and procedures of each schema loaded so far. */
  routines: ReadonlyMap<string, readonly RoutineInfo[]>;
};

const TABLE_KIND_LABELS: Readonly<Record<TableKind, string>> = {
  table: 'Table',
  view: 'View',
  materializedView: 'Materialized View',
};

/**
 * Every item, open tabs first, then saved queries, tables and views, and routines. A saved query or table that
 * already has a tab is listed once, as its tab. The schema is named only when the connection has several.
 */
export function buildItems(sources: ItemSources): OpenAnythingItem[] {
  const schemas = sources.tree?.schemas ?? [];
  const withSchema = (label: string, schema: string): string =>
    schemas.length > 1 ? `${label} · ${schema}` : label;
  const openIds = new Set(sources.tabs.map((tab) => tab.id));
  const openQueries = new Set(
    sources.tabs.flatMap((tab) =>
      tab.kind === 'query' && tab.queryId !== null ? [tab.queryId] : [],
    ),
  );

  const tabs: OpenAnythingItem[] = sources.tabs.map((tab) => ({
    kind: 'tab',
    id: `tab:${tab.id}`,
    name: tab.title,
    detail: 'Open Tab',
    tab,
  }));
  const queries: OpenAnythingItem[] = sources.queries
    .filter((query) => !openQueries.has(query.id))
    .map((query) => ({
      kind: 'query',
      id: `query:${query.id}`,
      name: query.name,
      detail: 'Saved Query',
      query,
    }));
  const tables: OpenAnythingItem[] = schemas.flatMap((schema) =>
    schema.tables
      .filter((table) => !openIds.has(tableTabId({ schema: schema.name, table: table.name })))
      .map((table) => ({
        kind: 'table' as const,
        id: `table:${schema.name}.${table.name}`,
        name: table.name,
        detail: withSchema(TABLE_KIND_LABELS[table.kind], schema.name),
        schema: schema.name,
        tableKind: table.kind,
      })),
  );
  const routines: OpenAnythingItem[] = [...sources.routines].flatMap(([schema, list]) =>
    list.map((routine) => ({
      kind: 'routine' as const,
      id: `routine:${schema}.${routine.kind}.${routine.signature || routine.name}`,
      name: routine.name,
      detail: withSchema(routine.kind === 'function' ? 'Function' : 'Procedure', schema),
      schema,
      routine,
    })),
  );
  return [...tabs, ...queries, ...tables, ...routines];
}
