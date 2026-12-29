import { HistoryEntry } from '@history/ipc/history-entry';

/** A section of the History panel: the current connection's entries, or the other connections'. */
export type HistoryGroup = {
  /** Shown above the rows; empty when the panel has only this group. */
  heading: string;
  rows: HistoryRow[];
};

/** One line of the History panel. */
export type HistoryRow = {
  entry: HistoryEntry;
  preview: string;
  when: string;
  stats: string;
  /** The connection's name when the entry belongs to another connection; empty for the current one. */
  connection: string;
};
