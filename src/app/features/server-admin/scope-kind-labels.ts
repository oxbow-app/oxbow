import { ScopeKind } from '@server-admin/ipc/grant-scope';

/** What each kind of scope is called in the Grant sheet's menu. */
export const SCOPE_KIND_LABELS: Readonly<Record<ScopeKind, string>> = {
  global: 'Whole Server',
  database: 'Database',
  schema: 'Schema',
  table: 'Table or View',
  allTables: 'All Tables in a Schema',
  defaultTables: 'Tables Created Later',
};
