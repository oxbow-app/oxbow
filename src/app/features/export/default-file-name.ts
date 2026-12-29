import { ExportOrigin } from '@export/models/export-target';

/** Characters macOS (or the save panel) rejects or treats specially in a file name. */
const UNSAFE = /[/:\\\0]/g;

/**
 * The save panel's suggested name: `<table or "query">-<yyyy-mm-dd>.<extension>`, dated in local time,
 * e.g. `orders-2026-10-22.csv`.
 */
export function defaultFileName(origin: ExportOrigin, extension: string, today: Date): string {
  const base = origin.kind === 'table' ? origin.table.table.replace(UNSAFE, '-') : 'query';
  const date = [
    today.getFullYear(),
    String(today.getMonth() + 1).padStart(2, '0'),
    String(today.getDate()).padStart(2, '0'),
  ].join('-');
  return `${base || 'export'}-${date}.${extension}`;
}
