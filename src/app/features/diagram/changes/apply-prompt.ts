import { DropSummary } from '@diagram/models/drop-summary';

/**
 * The question before applying a batch that drops tables or columns, or null when it drops none. `atomic`: the
 * engine rolls the whole batch back when a change fails (PostgreSQL); otherwise the message says the changes
 * before a failing one stay applied (MySQL).
 */
export function applyPrompt(
  drops: DropSummary,
  atomic: boolean,
): { heading: string; message: string } | null {
  const parts = [
    count(drops.tables, 'table', 'tables'),
    count(drops.columns, 'column', 'columns'),
  ].filter((part) => part !== null);
  if (parts.length === 0) {
    return null;
  }
  const what = parts.join(' and ');
  const loss = `The data in ${drops.tables + drops.columns === 1 ? 'it' : 'them'} is deleted and can’t be recovered.`;
  const partial = atomic
    ? ''
    : ' Changes are applied one table at a time: if one fails, the changes before it stay applied.';
  return { heading: `Drop ${what}?`, message: `${loss}${partial}` };
}

function count(n: number, one: string, many: string): string | null {
  if (n === 0) {
    return null;
  }
  return n === 1 ? `1 ${one}` : `${n} ${many}`;
}
