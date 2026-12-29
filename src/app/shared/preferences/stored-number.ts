/**
 * A parser for `StoredPreference`: the stored number when it is one of `allowed`, otherwise `fallback`.
 */
export function storedNumber(
  allowed: readonly number[],
  fallback: number,
): (stored: string | null) => number {
  return (stored) => {
    const value = Number(stored);
    return stored !== null && allowed.includes(value) ? value : fallback;
  };
}
