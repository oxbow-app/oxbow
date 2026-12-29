import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { TableReference } from '@editor/models/table-reference';

/** A table found in the catalog under its real name. */
export type ResolvedTable = { schema: string; table: string };

/**
 * The catalog table a name points at: `schema` when given, else the default schema, else the only schema that
 * has a table of that name. Names match ignoring case. Undefined when nothing matches or the name is ambiguous.
 */
export function resolveTable(
  names: SqlSchemaNames,
  schema: string | undefined,
  table: string,
): ResolvedTable | undefined {
  if (schema !== undefined) {
    const realSchema = findName(Object.keys(names.schemas), schema);
    const realTable = realSchema && findName(names.schemas[realSchema], table);
    return realSchema && realTable ? { schema: realSchema, table: realTable } : undefined;
  }
  if (names.defaultSchema !== undefined) {
    const inDefault = resolveTable(names, names.defaultSchema, table);
    if (inDefault) {
      return inDefault;
    }
  }
  const matches = Object.keys(names.schemas).flatMap((candidate) => {
    const found = resolveTable(names, candidate, table);
    return found ? [found] : [];
  });
  return matches.length === 1 ? matches[0] : undefined;
}

/** The catalog table a reference reads from, if it is a catalog table. */
export function resolveReference(
  names: SqlSchemaNames,
  reference: TableReference,
): ResolvedTable | undefined {
  return resolveTable(names, reference.schema, reference.table);
}

/** The real name that equals `wanted` exactly, else ignoring case. */
export function findName(candidates: readonly string[], wanted: string): string | undefined {
  const exact = candidates.find((candidate) => candidate === wanted);
  if (exact !== undefined) {
    return exact;
  }
  const lower = wanted.toLowerCase();
  return candidates.find((candidate) => candidate.toLowerCase() === lower);
}
