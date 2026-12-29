import { CellDisplay } from '@results/cells/models/cell-display';
import { GridValue } from '@shared/cells/grid-value';
import { formatArray } from '@results/cells/format/format-array';
import { formatBytes } from '@results/cells/format/format-bytes';
import { truncateText } from '@results/cells/format/truncate-text';
import { DISPLAY_TEXT_LIMIT } from '@results/cells/format/display-text-limit';

const NULL_DISPLAY: CellDisplay = { text: 'NULL', tone: 'null' };
const DEFAULT_DISPLAY: CellDisplay = { text: 'DEFAULT', tone: 'default' };
const TRUE_DISPLAY: CellDisplay = { text: 'true', tone: 'bool' };
const FALSE_DISPLAY: CellDisplay = { text: 'false', tone: 'bool' };

/** How the grid shows one value: one line, shortened, with the tone that colors and aligns it. */
export function formatCell(value: GridValue): CellDisplay {
  if (value === undefined) {
    return DEFAULT_DISPLAY;
  }
  const cell = value;
  switch (cell.type) {
    case 'null':
      return NULL_DISPLAY;
    case 'bool':
      return cell.value ? TRUE_DISPLAY : FALSE_DISPLAY;
    case 'int':
    case 'float':
      return { text: String(cell.value), tone: 'number' };
    case 'decimal':
      return { text: cell.value, tone: 'number' };
    case 'uuid':
      return { text: cell.value, tone: 'uuid' };
    case 'date':
    case 'time':
    case 'timestamp':
    case 'timestampTz':
      return { text: cell.value, tone: 'date' };
    case 'json':
      return { text: formatJson(cell.value), tone: 'json' };
    case 'bytes':
      return { text: formatBytes(cell.value), tone: 'bytes' };
    case 'array':
      return { text: truncateText(formatArray(cell.value, DISPLAY_TEXT_LIMIT * 2)), tone: 'other' };
    case 'other':
      return { text: truncateText(cell.value.text), tone: 'other' };
    case 'text':
      return { text: truncateText(cell.value), tone: 'text' };
  }
}

/**
 * JSON on one line, its line breaks and indentation folded into a space. Only the start of a long document is
 * folded: the cell shows `DISPLAY_TEXT_LIMIT` characters, and indentation shrinks by at most a few times.
 */
function formatJson(json: string): string {
  const head = json.slice(0, DISPLAY_TEXT_LIMIT * 4);
  const oneLine = head.replace(/\s*[\r\n]+\s*/g, ' ');
  return head.length < json.length
    ? `${oneLine.slice(0, DISPLAY_TEXT_LIMIT)}…`
    : truncateText(oneLine);
}
