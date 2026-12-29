/** Whether two arrays hold the same items in the same order (`===`), for a `computed`'s `equal`. */
export function sameItems<T>(a: readonly T[], b: readonly T[]): boolean {
  return a.length === b.length && a.every((item, index) => item === b[index]);
}
