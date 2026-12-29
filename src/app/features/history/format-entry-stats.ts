import { HistoryEntry } from '@history/ipc/history-entry';

/** "12 ms", "1.4 s", "2 min 5 s". */
export function formatDuration(ms: number): string {
  if (ms < 1000) {
    return `${ms} ms`;
  }
  if (ms < 60_000) {
    return `${Math.round(ms / 100) / 10} s`;
  }
  return `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`;
}

/** What the entry's second line says besides the time: duration and rows, or just the duration when it failed. */
export function formatEntryStats(entry: HistoryEntry): string {
  const duration = formatDuration(entry.durationMs);
  if (entry.rows === null) {
    return duration;
  }
  return `${duration} · ${entry.rows.toLocaleString('en-US')} ${entry.rows === 1 ? 'row' : 'rows'}`;
}

/** The list shows one line, so a long script is cut before its whitespace is collapsed. */
const PREVIEW_CHARS = 500;

/** The statement on one line, for the list. */
export function previewSql(sql: string): string {
  return sql.trimStart().slice(0, PREVIEW_CHARS).replace(/\s+/g, ' ').trim();
}
