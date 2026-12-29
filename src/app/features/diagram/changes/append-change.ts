import { ColumnDef, SchemaChange } from '@diagram/ipc/schema-change';

/**
 * `pending` with `change` added, folded into an earlier change when that change made what this one edits: renaming,
 * altering or dropping a column the batch adds rewrites or removes the `addColumn` (or the column in
 * `createTable`), renaming or dropping a table the batch creates rewrites or removes every change to it, and
 * dropping an index or a foreign key the batch adds removes it. Two alters of the same column in a row become
 * one, and none when the second undoes the first; so do two comments of the same table. Anything else goes at
 * the end.
 *
 * A fold happens only when nothing after the earlier change touches the same column or table, so the batch runs
 * the same as it would unfolded, with fewer statements.
 */
export function appendChange(
  pending: readonly SchemaChange[],
  change: SchemaChange,
): SchemaChange[] {
  return fold(pending, change) ?? [...pending, change];
}

function fold(pending: readonly SchemaChange[], change: SchemaChange): SchemaChange[] | null {
  switch (change.kind) {
    case 'renameTable':
      return withCreatedTable(pending, change.table, (created) =>
        created.map((later) => renameTableIn(later, change.table, change.newName)),
      );
    case 'dropTable':
      return withCreatedTable(pending, change.table, (created) =>
        created.filter((later) => !touchesTable(later, change.table)),
      );
    case 'renameColumn':
      return withLastColumnChange(pending, change.table, change.column, (last) =>
        madeColumn(last, change.column, (column) => [{ ...column, name: change.newName }]),
      );
    case 'alterColumn':
      return withLastColumnChange(pending, change.table, change.after.name, (last) => {
        if (last.kind === 'alterColumn') {
          return sameColumn(last.before, change.after) ? [] : [{ ...last, after: change.after }];
        }
        return madeColumn(last, change.after.name, () => [change.after]);
      });
    case 'dropColumn':
      return withLastColumnChange(pending, change.table, change.column, (last) =>
        last.kind === 'addColumn' ? [] : madeColumn(last, change.column, () => []),
      );
    case 'dropIndex':
      return withLastChange(
        pending,
        (earlier) => earlier.table === change.table && namesIndex(earlier, change.name),
        (last) => (last.kind === 'createIndex' ? [] : null),
      );
    case 'setTableComment':
      return withLastChange(
        pending,
        (earlier) => earlier.kind === 'setTableComment' && earlier.table === change.table,
        () => [change],
      );
    case 'dropForeignKey':
      return withLastChange(
        pending,
        (earlier) => earlier.table === change.table && namesForeignKey(earlier, change.name),
        (last) => (last.kind === 'addForeignKey' ? [] : null),
      );
    default:
      return null;
  }
}

/**
 * When the batch creates `table` and nothing before that touches the name, `pending` with the changes from the
 * `createTable` on replaced by `rewrite` of them; otherwise null.
 */
function withCreatedTable(
  pending: readonly SchemaChange[],
  table: string,
  rewrite: (created: SchemaChange[]) => SchemaChange[],
): SchemaChange[] | null {
  const at = pending.findIndex((change) => change.kind === 'createTable' && change.table === table);
  if (at === -1 || pending.slice(0, at).some((change) => touchesTable(change, table))) {
    return null;
  }
  return [...pending.slice(0, at), ...rewrite(pending.slice(at))];
}

/** `withLastChange` for the last change that touches `column` of `table`. */
function withLastColumnChange(
  pending: readonly SchemaChange[],
  table: string,
  column: string,
  replace: (last: SchemaChange) => SchemaChange[] | null,
): SchemaChange[] | null {
  return withLastChange(pending, (change) => touchesColumn(change, table, column), replace);
}

/**
 * `pending` with the last change that `matches` replaced by what `replace` makes of it (nothing removes it), or
 * null when no change matches or `replace` says no.
 */
function withLastChange(
  pending: readonly SchemaChange[],
  matches: (change: SchemaChange) => boolean,
  replace: (last: SchemaChange) => SchemaChange[] | null,
): SchemaChange[] | null {
  const at = lastIndexWhere(pending, matches);
  if (at === -1) {
    return null;
  }
  const replacement = replace(pending[at]);
  return replacement === null
    ? null
    : [...pending.slice(0, at), ...replacement, ...pending.slice(at + 1)];
}

/**
 * When `change` adds `column` (alone, or in a new table), `change` with the column replaced by what `edit` makes
 * of it (nothing drops it); otherwise null.
 */
function madeColumn(
  change: SchemaChange,
  column: string,
  edit: (column: ColumnDef) => ColumnDef[],
): SchemaChange[] | null {
  if (change.kind === 'addColumn' && change.column.name === column) {
    return edit(change.column).map((edited) => ({ ...change, column: edited }));
  }
  if (change.kind !== 'createTable') {
    return null;
  }
  const columns = change.columns.flatMap((candidate) =>
    candidate.name === column ? edit(candidate) : [candidate],
  );
  const renamed = new Map(
    change.columns.flatMap((candidate) =>
      candidate.name === column ? edit(candidate).map((edited) => [column, edited.name]) : [],
    ),
  );
  const primaryKey = change.primaryKey.flatMap((name) =>
    name !== column ? [name] : renamed.has(name) ? [renamed.get(name)!] : [],
  );
  return [{ ...change, columns, primaryKey }];
}

function renameTableIn(change: SchemaChange, from: string, to: string): SchemaChange {
  const renamed = change.table === from ? { ...change, table: to } : change;
  return renamed.kind === 'addForeignKey' && renamed.referencedTable === from
    ? { ...renamed, referencedTable: to }
    : renamed;
}

function touchesTable(change: SchemaChange, table: string): boolean {
  return (
    change.table === table ||
    (change.kind === 'renameTable' && change.newName === table) ||
    (change.kind === 'addForeignKey' && change.referencedTable === table)
  );
}

/** Whether `change` names `column` of `table`; renaming or dropping the table counts too. */
function touchesColumn(change: SchemaChange, table: string, column: string): boolean {
  if (change.kind === 'addForeignKey' && change.referencedTable === table) {
    return change.referencedColumns.includes(column);
  }
  if (change.kind === 'renameTable' && change.newName === table) {
    return true;
  }
  if (change.table !== table) {
    return false;
  }
  switch (change.kind) {
    case 'createTable':
      return change.columns.some((candidate) => candidate.name === column);
    case 'addColumn':
      return change.column.name === column;
    case 'renameColumn':
      return change.column === column || change.newName === column;
    case 'dropColumn':
      return change.column === column;
    case 'alterColumn':
      return change.after.name === column;
    case 'createIndex':
    case 'addForeignKey':
      return change.columns.includes(column);
    case 'renameTable':
    case 'dropTable':
      return true;
    case 'dropForeignKey':
    case 'dropIndex':
    case 'setTableComment':
      return false;
  }
}

function namesIndex(change: SchemaChange, name: string): boolean {
  return (change.kind === 'createIndex' || change.kind === 'dropIndex') && change.name === name;
}

function namesForeignKey(change: SchemaChange, name: string): boolean {
  return (
    (change.kind === 'addForeignKey' || change.kind === 'dropForeignKey') && change.name === name
  );
}

function sameColumn(a: ColumnDef, b: ColumnDef): boolean {
  return (
    a.name === b.name &&
    a.dataType === b.dataType &&
    a.nullable === b.nullable &&
    a.default === b.default &&
    a.autoIncrement === b.autoIncrement &&
    a.onUpdate === b.onUpdate &&
    a.comment === b.comment &&
    a.collation === b.collation
  );
}

function lastIndexWhere(
  pending: readonly SchemaChange[],
  matches: (change: SchemaChange) => boolean,
): number {
  for (let at = pending.length - 1; at >= 0; at--) {
    if (matches(pending[at])) {
      return at;
    }
  }
  return -1;
}
