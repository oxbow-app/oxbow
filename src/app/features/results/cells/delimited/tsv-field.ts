import { GridValue } from '@shared/cells/grid-value';
import { cellToText } from '@results/cells/format/cell-to-text';

/** One clipboard field: NULL and DEFAULT spelled out, quoted when it holds a tab, newline or quote. */
export function tsvField(value: GridValue): string {
  if (value === undefined) {
    return 'DEFAULT';
  }
  const text = cellToText(value);
  if (text === null) {
    return 'NULL';
  }
  if (!/[\t\n\r"]/.test(text)) {
    return text;
  }
  return `"${text.replace(/"/g, '""')}"`;
}
