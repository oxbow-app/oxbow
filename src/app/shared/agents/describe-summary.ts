import { ScriptSummary } from '@core/ipc/common/script-summary';

const PARTS: readonly [keyof ScriptSummary, string, string][] = [
  ['reads', 'read', 'reads'],
  ['writes', 'write', 'writes'],
  ['schemaChanges', 'schema change', 'schema changes'],
  ['other', 'other statement', 'other statements'],
];

/** "2 reads, 1 schema change", leaving out what is zero. */
export function describeSummary(summary: ScriptSummary): string {
  return PARTS.filter(([key]) => summary[key] > 0)
    .map(([key, one, many]) => `${summary[key]} ${summary[key] === 1 ? one : many}`)
    .join(', ');
}
