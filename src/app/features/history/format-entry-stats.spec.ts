import { HistoryEntry } from '@history/ipc/history-entry';
import { formatDuration, formatEntryStats, previewSql } from './format-entry-stats';

const entry = (overrides: Partial<HistoryEntry>): HistoryEntry => ({
  sql: 'select 1',
  connectionId: 'c',
  executedAtMs: 0,
  durationMs: 12,
  rows: 3,
  error: null,
  ...overrides,
});

describe('formatDuration', () => {
  it('uses milliseconds, seconds and minutes', () => {
    expect(formatDuration(0)).toBe('0 ms');
    expect(formatDuration(999)).toBe('999 ms');
    expect(formatDuration(1000)).toBe('1 s');
    expect(formatDuration(1449)).toBe('1.4 s');
    expect(formatDuration(125_000)).toBe('2 min 5 s');
  });
});

describe('formatEntryStats', () => {
  it('shows duration and rows', () => {
    expect(formatEntryStats(entry({}))).toBe('12 ms · 3 rows');
    expect(formatEntryStats(entry({ rows: 1 }))).toBe('12 ms · 1 row');
    expect(formatEntryStats(entry({ rows: 12345 }))).toBe('12 ms · 12,345 rows');
    expect(formatEntryStats(entry({ rows: 0 }))).toBe('12 ms · 0 rows');
  });

  it('shows only the duration when the statement failed', () => {
    expect(formatEntryStats(entry({ rows: null, error: 'boom' }))).toBe('12 ms');
  });
});

describe('previewSql', () => {
  it('puts the statement on one line', () => {
    expect(previewSql('  select a,\n\tb\n  from t  ')).toBe('select a, b from t');
  });
});
