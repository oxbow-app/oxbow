import { numberedName } from '@queries/numbered-name';

/** "Untitled Query", or "Untitled Query 2", 3… when that name is taken (ignoring case). */
export function untitledName(taken: readonly string[]): string {
  return numberedName('Untitled Query', taken);
}
