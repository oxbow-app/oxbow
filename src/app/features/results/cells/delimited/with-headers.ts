import { GridValue } from '@shared/cells/grid-value';

/**
 * Adds the column names to the copied values: a first row of names, or, when the grid is `transposed` (each
 * line of the copied text is a column), each line's name in front of it. `names` follow the order of the text.
 */
export function withHeaders(
  rows: readonly (readonly GridValue[])[],
  names: readonly string[],
  transposed: boolean,
): GridValue[][] {
  const named = names.map((name): GridValue => ({ type: 'text', value: name }));
  return transposed
    ? rows.map((row, i) => [named[i], ...row])
    : [named, ...rows.map((row) => [...row])];
}
