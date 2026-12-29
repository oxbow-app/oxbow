import { Cell } from '@core/ipc/common/cell';
import { CellType } from '@shared/cells/cell-type';
import { ParsedInput } from '@row-edits/models/parsed-input';
import { parseBool } from './parse-bool';
import { parseBytes } from './parse-bytes';
import { parseFloatValue } from './parse-float-value';
import { parseInteger } from './parse-integer';
import { parseJson } from './parse-json';

const NULL_CELL: Cell = { type: 'null' };
const DECIMAL = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;
const UUID = /^[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}$/i;

/**
 * Reads the text typed into a cell editor as a value of the column's type. `null` text means the user chose
 * NULL. An empty field is NULL for every type but text, where it is the empty string. The server still parses
 * the text by the column's real type, so this only catches what is clearly wrong.
 */
export function parseCellInput(type: CellType, text: string | null, typeName: string): ParsedInput {
  if (text === null) {
    return { ok: true, cell: NULL_CELL };
  }
  if (type === 'text') {
    return { ok: true, cell: { type: 'text', value: text } };
  }
  const value = text.trim();
  if (value === '') {
    return { ok: true, cell: NULL_CELL };
  }
  switch (type) {
    case 'int':
      return parseInteger(value);
    case 'float':
      return parseFloatValue(value);
    case 'decimal':
      return DECIMAL.test(value)
        ? { ok: true, cell: { type: 'decimal', value } }
        : { ok: false, message: 'Enter a number.' };
    case 'bool':
      return parseBool(value);
    case 'bytes':
      return parseBytes(value);
    case 'json':
      return parseJson(value);
    case 'uuid':
      return UUID.test(value)
        ? { ok: true, cell: { type: 'uuid', value: value.toLowerCase() } }
        : { ok: false, message: 'Enter a UUID, like 2c81be95-9a40-41c3-8f0e-6d1c2b7a9e44.' };
    case 'other':
      return { ok: true, cell: { type: 'other', value: { typeName, text: value } } };
    case 'array':
      return { ok: false, message: 'Arrays can’t be edited in the grid yet.' };
    case 'date':
    case 'time':
    case 'timestamp':
    case 'timestampTz':
      return { ok: true, cell: { type, value } };
    default:
      return { ok: true, cell: { type: 'text', value } };
  }
}
