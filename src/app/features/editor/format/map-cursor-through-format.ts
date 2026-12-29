/**
 * Where a cursor goes when `before` is re-laid out as `after`. Formatting only moves whitespace, so a cursor is
 * tracked by how many non-space characters precede it: next to the same token as before. A cursor directly
 * before a token stays before it (not at the end of the previous line); anywhere else it stays after the token
 * that preceded it. `offset` and the result are indexes into `before` and `after`.
 */
export function mapCursorThroughFormat(before: string, after: string, offset: number): number {
  const passed = countNonSpace(before.slice(0, offset));
  const beforeAToken = offset < before.length && !/\s/.test(before[offset]);
  return beforeAToken ? startOfToken(after, passed) : endOfToken(after, passed);
}

/** Counts UTF-16 code units, like the string indexes the editor uses. */
function countNonSpace(text: string): number {
  let count = 0;
  for (let i = 0; i < text.length; i++) {
    if (!/\s/.test(text[i])) {
      count++;
    }
  }
  return count;
}

/** The index just after the `count`-th non-space character (0 when `count` is 0). */
function endOfToken(text: string, count: number): number {
  if (count === 0) {
    return 0;
  }
  let seen = 0;
  for (let i = 0; i < text.length; i++) {
    if (!/\s/.test(text[i]) && ++seen === count) {
      return i + 1;
    }
  }
  return text.length;
}

/** The index of the non-space character that comes right after the first `count` ones. */
function startOfToken(text: string, count: number): number {
  let seen = 0;
  for (let i = 0; i < text.length; i++) {
    if (/\s/.test(text[i])) {
      continue;
    }
    if (seen === count) {
      return i;
    }
    seen++;
  }
  return text.length;
}
