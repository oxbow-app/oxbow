import type { SqlEditorHandle } from '@editor/models/sql-editor-handle';
import type { SqlEditorOptions } from '@editor/models/sql-editor-options';

/**
 * Loads CodeMirror on demand. The dynamic `import()` is what keeps the whole library out of the initial
 * bundle; nothing else may import `create-sql-editor` statically.
 */
export async function loadSqlEditor(options: SqlEditorOptions): Promise<SqlEditorHandle> {
  const { createSqlEditor } = await import('./create-sql-editor');
  return createSqlEditor(options);
}
