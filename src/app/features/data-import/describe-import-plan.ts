import { ImportPreview } from '@data-import/ipc/import-preview';
import { ImportTargetDraft } from '@data-import/models/import-target-draft';

const COUNT = new Intl.NumberFormat('en-US');

/**
 * The sentence beside Import: how many rows go where ("3 rows into a new table, new_books. All or nothing."),
 * or what is missing before they can.
 */
export function describeImportPlan(preview: ImportPreview, draft: ImportTargetDraft): string {
  const missing = missingChoice(draft);
  if (missing !== null) {
    return missing;
  }
  const rows = preview.moreRows ? 'Every row' : rowCount(preview.sampledRows);
  const into =
    draft.destination === 'new' ? `a new table, ${draft.newTableName.trim()}` : `${draft.table}`;
  return `${rows} into ${into}. All or nothing.`;
}

/** "Import 3 Rows"; "Import All Rows" when the preview did not reach the end of the file. */
export function importButtonLabel(preview: ImportPreview | undefined): string {
  if (preview === undefined) {
    return 'Import';
  }
  if (preview.moreRows) {
    return 'Import All Rows';
  }
  const rows = preview.sampledRows;
  return `Import ${COUNT.format(rows)} ${rows === 1 ? 'Row' : 'Rows'}`;
}

function rowCount(rows: number): string {
  return `${COUNT.format(rows)} ${rows === 1 ? 'row' : 'rows'}`;
}

/** Mirrors the checks of `buildImportTarget`, in words. */
function missingChoice(draft: ImportTargetDraft): string | null {
  if (draft.destination === 'existing') {
    if (draft.table === null) {
      return 'Pick the table to import into.';
    }
    const mapped = [...draft.mapping.values()].some((target) => target !== null);
    return mapped ? null : 'Pick a table column for at least one file column.';
  }
  if (draft.newTableName.trim() === '') {
    return 'Give the new table a name.';
  }
  const included = draft.newColumns.filter((column) => column.included);
  if (included.length === 0) {
    return 'Pick at least one column to import.';
  }
  const incomplete = included.some(
    (column) => column.name.trim() === '' || column.dataType.trim() === '',
  );
  return incomplete ? 'Every column needs a name and a type.' : null;
}
