import { Cell } from '@core/ipc/common/cell';
import { cellToText } from '@results/cells/format/cell-to-text';

/**
 * An array in PostgreSQL's literal style, `{1,2,NULL}`; elements with commas or spaces are quoted. With
 * `maxLength`, it stops adding elements once the text is longer than that: the grid cuts it anyway, and a large
 * array is not formatted whole for one line.
 */
export function formatArray(items: readonly Cell[], maxLength = Infinity): string {
  const parts: string[] = [];
  let length = 2;
  for (const item of items) {
    if (length > maxLength) {
      break;
    }
    const part = formatItem(item);
    parts.push(part);
    length += part.length + 1;
  }
  return `{${parts.join(',')}}`;
}

function formatItem(item: Cell): string {
  const text = cellToText(item);
  if (text === null) {
    return 'NULL';
  }
  if (item.type === 'array' || !/[\s,{}"\\]/.test(text)) {
    return text;
  }
  return `"${text.replace(/["\\]/g, '\\$&')}"`;
}
