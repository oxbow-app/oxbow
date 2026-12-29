import type { SqlViewerHandle } from '@editor/models/sql-viewer-handle';
import type { SqlViewerOptions } from '@editor/models/sql-viewer-options';

/** Loads CodeMirror on demand for a read-only view (see `loadSqlEditor`); nothing imports `create-sql-viewer` statically. */
export async function loadSqlViewer(options: SqlViewerOptions): Promise<SqlViewerHandle> {
  const { createSqlViewer } = await import('./create-sql-viewer');
  return createSqlViewer(options);
}
