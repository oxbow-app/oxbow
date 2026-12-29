import { SqlEditorComponent } from '@editor/sql-editor/sql-editor.component';

/** What a query session drives on its tab's editor, for the toolbar, the native menu and the history panel. */
export type QueryEditorPort = Pick<
  SqlEditorComponent,
  | 'runCurrentStatement'
  | 'runAllStatements'
  | 'explainCurrentStatement'
  | 'formatScript'
  | 'insertAtCursor'
  | 'insertAndRun'
>;
