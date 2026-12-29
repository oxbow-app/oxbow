import { Utf16Span } from './utf16-span';

/** The errors found in a script before running it (Rust `sql::ScriptCheck`). */
export type ScriptCheck = {
  diagnostics: SqlDiagnostic[];
  /** Tables whose columns were not in the catalog sent; checking again with them may find more. */
  columnsNeeded: CatalogTable[];
};

/** A catalog table by its real name (Rust `sql::CatalogTable`). */
export type CatalogTable = {
  schema: string;
  table: string;
};

/** One error and where it is, in UTF-16 units (Rust `sql::SqlDiagnostic`). */
export type SqlDiagnostic = {
  span: Utf16Span;
  problem: SqlProblem;
};

/** What is wrong (Rust `sql::SqlProblem`). Names are as the script writes them, unquoted. */
export type SqlProblem =
  | { kind: 'unterminatedString' }
  | { kind: 'unterminatedQuotedName' }
  | { kind: 'unterminatedComment' }
  | { kind: 'unclosedParenthesis' }
  | { kind: 'unopenedParenthesis' }
  | { kind: 'unknownStatement'; word: string }
  | { kind: 'unknownSchema'; schema: string }
  | { kind: 'unknownTable'; schema: string | null; table: string }
  /** `tables` are the names or aliases the column was looked for in. */
  | { kind: 'unknownColumn'; column: string; tables: string[] }
  | { kind: 'unknownQualifier'; name: string };
