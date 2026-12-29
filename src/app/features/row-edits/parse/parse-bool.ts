import { ParsedInput } from '@row-edits/models/parsed-input';

/** Reads `true` or `false`, in any letter case. */
export function parseBool(value: string): ParsedInput {
  const lower = value.toLowerCase();
  if (lower === 'true' || lower === 'false') {
    return { ok: true, cell: { type: 'bool', value: lower === 'true' } };
  }
  return { ok: false, message: 'Choose true or false.' };
}
