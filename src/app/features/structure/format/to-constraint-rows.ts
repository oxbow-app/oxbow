import { TableStructure } from '@structure/ipc/table-structure';
import { ConstraintRow } from '@structure/models/constraint-row';

/** The primary key, then unique and check constraints, each group in the backend's (name) order. */
export function toConstraintRows(structure: TableStructure): ConstraintRow[] {
  const key = structure.primaryKey;
  return [
    ...(key === null
      ? []
      : [{ kind: 'Primary Key' as const, name: key.name, definition: key.columns.join(', ') }]),
    ...structure.uniques.map((unique) => ({
      kind: 'Unique' as const,
      name: unique.name,
      definition: unique.columns.join(', '),
    })),
    ...structure.checks.map((check) => ({
      kind: 'Check' as const,
      name: check.name,
      definition: check.expression,
    })),
  ];
}
