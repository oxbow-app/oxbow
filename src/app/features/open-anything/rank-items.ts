import { OpenAnythingItem } from '@open-anything/models/open-anything-item';

/** How many items the list shows at most; past that, typing narrows it. */
export const MAX_ITEMS = 50;

/** How well a name matches, best first; a name that does not match has none. */
enum Match {
  Exact,
  Prefix,
  WordStart,
  Substring,
  Subsequence,
}

/**
 * The items whose name matches `query` (ignoring case), best first: the exact name, then names starting with
 * it, then names with a word starting with it (`order` finds `customer_orders`), then names holding it, then
 * names holding its letters in order (`cuor` finds `customer_orders`). Ties keep the order of `items`. An
 * empty query keeps every item in order. At most `MAX_ITEMS`.
 */
export function rankItems(items: readonly OpenAnythingItem[], query: string): OpenAnythingItem[] {
  const needle = query.trim().toLowerCase();
  if (needle === '') {
    return items.slice(0, MAX_ITEMS);
  }
  return items
    .map((item, index) => ({ item, index, match: matchOf(item.name.toLowerCase(), needle) }))
    .filter(
      (ranked): ranked is { item: OpenAnythingItem; index: number; match: Match } =>
        ranked.match !== undefined,
    )
    .sort((a, b) => a.match - b.match || a.index - b.index)
    .slice(0, MAX_ITEMS)
    .map(({ item }) => item);
}

function matchOf(name: string, needle: string): Match | undefined {
  if (name === needle) {
    return Match.Exact;
  }
  if (name.startsWith(needle)) {
    return Match.Prefix;
  }
  const at = name.indexOf(needle);
  if (at !== -1) {
    return startsWord(name, needle) ? Match.WordStart : Match.Substring;
  }
  return isSubsequence(name, needle) ? Match.Subsequence : undefined;
}

/** Whether `needle` appears right after a `_`, `.`, space or `-` in `name`. */
function startsWord(name: string, needle: string): boolean {
  for (let at = name.indexOf(needle); at !== -1; at = name.indexOf(needle, at + 1)) {
    if (at > 0 && /[_.\s-]/.test(name[at - 1])) {
      return true;
    }
  }
  return false;
}

function isSubsequence(name: string, needle: string): boolean {
  let found = 0;
  for (const char of name) {
    if (char === needle[found]) {
      found++;
      if (found === needle.length) {
        return true;
      }
    }
  }
  return false;
}
