import { foldText } from '@connections/search/fold-text';

/** The words of a search, folded with `foldText`; none when it is blank. */
export function searchTerms(query: string): string[] {
  return foldText(query)
    .split(/\s+/)
    .filter((term) => term !== '');
}
