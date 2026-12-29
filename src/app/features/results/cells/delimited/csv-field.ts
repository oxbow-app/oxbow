import { GridValue } from '@shared/cells/grid-value';
import { cellToText } from '@results/cells/format/cell-to-text';

/**
 * One CSV field (RFC 4180): NULL and an unset inserted value are left empty and an empty string is `""`, so
 * the two stay apart; a field with a comma, a quote or a line break is quoted.
 */
export function csvField(value: GridValue): string {
  if (value === undefined) {
    return '';
  }
  const text = cellToText(value);
  if (text === null) {
    return '';
  }
  if (text === '') {
    return '""';
  }
  return /[,"\n\r]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}
