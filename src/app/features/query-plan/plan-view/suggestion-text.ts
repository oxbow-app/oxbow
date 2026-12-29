import { IndexSuggestion } from '@query-plan/ipc/query-plan';

/** Why an index is suggested, in one sentence: what the statement does today and what the index is on. */
export function suggestionText(suggestion: IndexSuggestion): string {
  const columns = suggestion.columns.join(', ');
  const use = suggestion.reason === 'join' ? 'join on' : 'filter by';
  return `The statement reads every row of ${suggestion.table} to ${use} ${columns}. An index on ${columns} would let it read only the rows it needs.`;
}
