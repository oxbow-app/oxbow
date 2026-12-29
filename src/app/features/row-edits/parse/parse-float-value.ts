import { ParsedInput } from '@row-edits/models/parsed-input';

const DECIMAL = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;
const SPECIAL_FLOATS = ['NaN', 'Infinity', '-Infinity'] as const;

/** Reads a float, including `NaN` and the infinities in any letter case. */
export function parseFloatValue(value: string): ParsedInput {
  const special = SPECIAL_FLOATS.find((name) => name.toLowerCase() === value.toLowerCase());
  if (special !== undefined) {
    return { ok: true, cell: { type: 'float', value: special } };
  }
  if (!DECIMAL.test(value)) {
    return { ok: false, message: 'Enter a number.' };
  }
  return { ok: true, cell: { type: 'float', value: Number(value) } };
}
