/** `base`, or "`base` 2", 3… when that name is taken (ignoring case). */
export function numberedName(base: string, taken: readonly string[]): string {
  const names = new Set(taken.map((name) => name.trim().toLowerCase()));
  if (!names.has(base.toLowerCase())) {
    return base;
  }
  let n = 2;
  while (names.has(`${base} ${n}`.toLowerCase())) {
    n += 1;
  }
  return `${base} ${n}`;
}
