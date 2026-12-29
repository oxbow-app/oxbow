import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlColumnLoader } from './sql-column-loader';
import { SqlSchemaNames } from './sql-schema-names';
import { SqlScriptChecker } from './sql-script-checker';
import { TableLinkClick } from './table-link';

export type SqlEditorOptions = {
  parent: HTMLElement;
  text: string;
  engine: EngineKind;
  schema: SqlSchemaNames | undefined;
  loadColumns: SqlColumnLoader | undefined;
  /** Finds the errors the editor underlines before the script runs. */
  checkScript: SqlScriptChecker;
  commands: SqlEditorCommands;
  /** The text changed by typing, pasting or any other editor transaction. */
  onTextChange(text: string): void;
  /** An edit removed the error mark. */
  onErrorCleared(): void;
  /** Whether the platform's command key is held (⌘ on macOS, Ctrl elsewhere), for table links. */
  isCommandKey(event: MouseEvent | KeyboardEvent): boolean;
  /** A table name was ⌘-clicked. */
  onOpenTable(click: TableLinkClick): void;
};

/** What the editor keys call back into. Each returns nothing; the wrapper decides whether it may run. */
export type SqlEditorCommands = {
  runCurrent(): void;
  runAll(): void;
  cancel(): void;
  explain(): void;
  format(): void;
};
