/** "Late shipments copy", or "Late shipments copy 2", 3… when that name is taken (ignoring case). */
export function copyName(name: string, taken: readonly string[]): string {
  const names = new Set(taken.map((other) => other.trim().toLowerCase()));
  const base = `${name} copy`;
  if (!names.has(base.toLowerCase())) {
    return base;
  }
  let n = 2;
  while (names.has(`${base} ${n}`.toLowerCase())) {
    n += 1;
  }
  return `${base} ${n}`;
}
