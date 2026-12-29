import { ParsedInput } from '@row-edits/models/parsed-input';

/** Reads hex bytes, with or without a `0x` or `\\x` prefix, as the lowercase hex the wire carries. */
export function parseBytes(value: string): ParsedInput {
  const hex = value.replace(/^(0x|\\x)/i, '');
  if (!/^([0-9a-f]{2})*$/i.test(hex)) {
    return { ok: false, message: 'Enter bytes as hex, like 0x89504e47.' };
  }
  return { ok: true, cell: { type: 'bytes', value: hex.toLowerCase() } };
}
