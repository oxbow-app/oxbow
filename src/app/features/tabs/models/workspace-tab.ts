import { TableKind } from '@core/ipc/common/table-kind';
import { TableRef } from '@core/ipc/common/table-ref';
import { ObjectSelection } from '@core/ipc/common/object-selection';
import { AgentSqlOrigin } from './agent-sql-origin';

/** One tab of the workspace tab bar. Switch on `kind` to pick what the content area shows. */
export type WorkspaceTab =
  QueryTab | TableTab | DiagramTab | AgentTab | ServerTab | DefinitionTab | DataSearchTab;

/** The Search Data tab of the open connection: a value looked for in every table of a scope. One at most. */
export type DataSearchTab = {
  kind: 'search';
  id: string;
  title: string;
};

/**
 * A tab tied to one function, procedure or trigger: its `CREATE` script in an editor, applied to the database
 * with Apply. `title` is the object's name.
 */
export type DefinitionTab = {
  kind: 'definition';
  id: string;
  title: string;
  object: ObjectSelection;
};

/** What a server administration tab shows: the server's sessions, or its users and their privileges. */
export type ServerPage = 'processes' | 'users';

/** A server administration tab of the open connection; one per page. */
export type ServerTab = {
  kind: 'server';
  id: string;
  title: string;
  page: ServerPage;
};

/** The Agent Activity tab: what agents may do on the open connection and the calls they made on it. */
export type AgentTab = {
  kind: 'agent';
  id: string;
  title: string;
};

/** A tab with the diagram of one schema. `title` is the schema name. */
export type DiagramTab = {
  kind: 'diagram';
  id: string;
  title: string;
  schema: string;
};

/**
 * A tab with a SQL editor and its results, showing one saved query or one `.sql` file. `title` is the query's
 * name, or the file's. SQL an agent left is not saved until the user edits it, so the saved queries never fill
 * with what they did not keep.
 */
export type QueryTab = {
  kind: 'query';
  id: string;
  title: string;
  /** The saved query the tab edits; null for a file, or an agent's SQL the user has not edited yet. */
  queryId: string | null;
  /** Set while the tab shows an agent's SQL and its notice. */
  fromAgent?: AgentSqlOrigin;
  /** The `.sql` file the tab is tied to: Save writes it, and nothing saves it by itself. */
  file?: QueryFile;
};

/** A `.sql` file on disk, by its full path. */
export type QueryFile = {
  path: string;
};

/** A tab browsing one table or view from the sidebar. `title` is the table name. */
export type TableTab = {
  kind: 'table';
  id: string;
  title: string;
  table: TableRef;
  /** Table or view, for its icon. */
  tableKind: TableKind;
};
