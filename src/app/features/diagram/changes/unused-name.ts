/** `base`, or `base_2`, `base_3`… : the first one not in `taken`. */
export function unusedName(base: string, taken: readonly string[]): string {
  const names = new Set(taken);
  if (!names.has(base)) {
    return base;
  }
  let suffix = 2;
  while (names.has(`${base}_${suffix}`)) {
    suffix++;
  }
  return `${base}_${suffix}`;
}
