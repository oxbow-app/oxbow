import { ParsedInput } from '@row-edits/models/parsed-input';

const INTEGER = /^[+-]?\d+$/;

/** Reads a whole number; one beyond ±(2^53 − 1) stays a string of its digits so it is never rounded. */
export function parseInteger(value: string): ParsedInput {
  if (!INTEGER.test(value)) {
    return { ok: false, message: 'Enter a whole number.' };
  }
  const digits = BigInt(value).toString();
  const number = Number(digits);
  return { ok: true, cell: { type: 'int', value: Number.isSafeInteger(number) ? number : digits } };
}
