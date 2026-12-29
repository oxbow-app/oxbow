import { GrantScope } from '@server-admin/ipc/grant-scope';

/** Where a grant applies, as the Users tab lists it: `Database shop`, `Table sales.orders`. */
export function scopeLabel(scope: GrantScope): string {
  switch (scope.kind) {
    case 'global':
      return 'Whole server';
    case 'database':
      return `Database ${scope.database}`;
    case 'schema':
      return `Schema ${scope.schema}`;
    case 'table':
      return `Table ${scope.schema}.${scope.table}`;
    case 'allTables':
      return `All tables in ${scope.schema}`;
    case 'defaultTables':
      return scope.schema === null
        ? `Tables ${scope.owner} creates later`
        : `Tables ${scope.owner} creates later in ${scope.schema}`;
  }
}
