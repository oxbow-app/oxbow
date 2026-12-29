/** What a default export file name is made of; `database` is undefined when it could not be found out. */
export type DiagramFileNameParts = {
  schema: string;
  database: string | undefined;
  /** Whether the database holds schemas of their own (PostgreSQL), so both name the diagram. */
  schemasInDatabase: boolean;
  format: string;
};

/** Characters a file name cannot hold on at least one of macOS, Windows or Linux. */
const FORBIDDEN_IN_FILE_NAMES = /[/\\:*?"<>|]/g;

/**
 * The name the save panel proposes: `database-schema-diagram.png` where a database holds schemas, and
 * `database-diagram.png` where the schema is the database itself. Falls back to the schema alone when the
 * database is not known.
 */
export function diagramFileName({
  schema,
  database,
  schemasInDatabase,
  format,
}: DiagramFileNameParts): string {
  const names =
    database === undefined ? [schema] : schemasInDatabase ? [database, schema] : [database];
  const base = names.map((name) => name.replace(FORBIDDEN_IN_FILE_NAMES, '-')).join('-');
  return `${base}-diagram.${format}`;
}
