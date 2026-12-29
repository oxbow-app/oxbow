import { Cell } from '@core/ipc/common/cell';
import { ParameterEntry } from '@query-parameters/models/parameter-entry';

/** A number as it must be typed: an optional sign, digits, an optional fraction and exponent. */
export const NUMBER_TEXT = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;

/**
 * The values to bind, by parameter name. A number that is a safe integer goes as an integer, any other number
 * as an exact decimal (so `0.1` is never rounded), text as text and `NULL` as null.
 */
export function toParameterCells(entries: readonly ParameterEntry[]): Record<string, Cell> {
  return Object.fromEntries(entries.map((entry) => [entry.name, toCell(entry)]));
}

function toCell(entry: ParameterEntry): Cell {
  if (entry.type === 'null') {
    return { type: 'null' };
  }
  if (entry.type === 'text') {
    return { type: 'text', value: entry.value };
  }
  const text = entry.value.trim();
  const integer = /^[+-]?\d+$/.test(text) ? Number(text) : NaN;
  return Number.isSafeInteger(integer)
    ? { type: 'int', value: integer }
    : { type: 'decimal', value: text };
}
