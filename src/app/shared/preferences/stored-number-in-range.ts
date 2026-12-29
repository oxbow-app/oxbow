/**
 * A parser for `StoredPreference`: the stored number when it lies between `min` and `max`, otherwise `fallback`.
 */
export function storedNumberInRange(
  min: number,
  max: number,
  fallback: number,
): (stored: string | null) => number {
  return (stored) => {
    const value = Number(stored);
    return stored !== null && value >= min && value <= max ? value : fallback;
  };
}
