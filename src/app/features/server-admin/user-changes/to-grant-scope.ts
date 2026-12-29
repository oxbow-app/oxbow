import { GrantScope } from '@server-admin/ipc/grant-scope';
import { GrantDraft } from '@server-admin/user-changes/models/user-change-drafts';

/** The scope the Grant sheet's fields name; default privileges with no schema apply in every schema. */
export function toGrantScope(draft: GrantDraft): GrantScope {
  switch (draft.scope) {
    case 'global':
      return { kind: 'global' };
    case 'database':
      return { kind: 'database', database: draft.database };
    case 'schema':
      return { kind: 'schema', schema: draft.schema };
    case 'table':
      return { kind: 'table', schema: draft.schema, table: draft.table };
    case 'allTables':
      return { kind: 'allTables', schema: draft.schema };
    case 'defaultTables':
      return {
        kind: 'defaultTables',
        schema: draft.schema === '' ? null : draft.schema,
        owner: draft.owner.trim(),
      };
  }
}
