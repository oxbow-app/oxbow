import { ParsedInput } from '@row-edits/models/parsed-input';

/** Checks that the text is JSON and keeps it as typed (key order and big numbers survive). */
export function parseJson(value: string): ParsedInput {
  try {
    JSON.parse(value);
    return { ok: true, cell: { type: 'json', value } };
  } catch {
    return { ok: false, message: 'Enter valid JSON.' };
  }
}
