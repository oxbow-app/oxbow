import { ColumnMappingChoice } from '@data-import/models/import-target-draft';

/**
 * Pairs each file column with the table column of the same name (exactly, else ignoring case and
 * spaces versus underscores), or with none. A choice the user made before (`previous`) wins while its table
 * column still exists.
 */
export function matchColumns(
  fileColumns: readonly string[],
  tableColumns: readonly string[],
  previous?: ColumnMappingChoice,
): ColumnMappingChoice {
  const loose = (name: string) =>
    name
      .trim()
      .toLowerCase()
      .replace(/[\s_]+/g, '_');
  const choice = new Map<string, string | null>();
  for (const source of fileColumns) {
    const kept = previous?.get(source);
    if (kept === null || (kept !== undefined && tableColumns.includes(kept))) {
      choice.set(source, kept);
      continue;
    }
    const exact = tableColumns.find((column) => column === source);
    const close = tableColumns.find((column) => loose(column) === loose(source));
    choice.set(source, exact ?? close ?? null);
  }
  return choice;
}
