/** Rows become columns: `matrix[i][j]` ends up at `[j][i]`. Every row must be as long as the first. */
export function transposeMatrix<T>(matrix: readonly (readonly T[])[]): T[][] {
  const width = matrix[0]?.length ?? 0;
  return Array.from({ length: width }, (_, col) => matrix.map((row) => row[col]));
}
