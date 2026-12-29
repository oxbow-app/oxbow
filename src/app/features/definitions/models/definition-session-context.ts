import { ObjectSelection } from '@core/ipc/common/object-selection';

/** What a `DefinitionSession` needs from the app: the backend calls and the window's session. */
export type DefinitionSessionContext = {
  loadDefinition(sessionId: string, object: ObjectSelection): Promise<string>;
  previewDefinition(sessionId: string, object: ObjectSelection, script: string): Promise<string[]>;
  applyDefinition(sessionId: string, object: ObjectSelection, script: string): Promise<void>;
  /** The definition changed in the database: views of the schema load it again. */
  schemaChanged(): void;
  sessionId(): string | null;
};
