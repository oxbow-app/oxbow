import { MariaSQL, MySQL, PostgreSQL, SQLDialect, SQLite } from '@codemirror/lang-sql';
import { LanguageSupport } from '@codemirror/language';
import type { Extension } from '@codemirror/state';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { createCompletionSource } from '@editor/completion/create-completion-source';
import { keywordCompletion } from '@editor/completion/keyword-completion';
import { SqlColumnLoader } from '@editor/models/sql-column-loader';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { withSqlRoutineBodies } from './sql-routine-bodies';

const DIALECTS: Readonly<Record<EngineKind, SQLDialect>> = {
  postgres: PostgreSQL,
  mySql: MySQL,
  mariaDb: MariaSQL,
  sqlite: SQLite,
};

/**
 * The CodeMirror SQL language for an engine: highlighting and keyword completion from the dialect (none after
 * a dot, see `keywordCompletion`), plus Oxbow's table, column and alias completion over the schema names (see
 * `createCompletionSource`). On PostgreSQL a routine's dollar-quoted body is highlighted as SQL (see `withSqlRoutineBodies`).
 */
export function buildSqlLanguage(
  engine: EngineKind,
  schema: SqlSchemaNames | undefined,
  loadColumns?: SqlColumnLoader,
): Extension {
  const dialect = DIALECTS[engine];
  // Only PostgreSQL has dollar-quoted routine bodies; the configured language keeps the dialect's data, so
  // the completion registered on the dialect still applies.
  const language =
    engine === 'postgres' ? withSqlRoutineBodies(dialect.language) : dialect.language;
  const keywords = keywordCompletion(dialect);
  const autocomplete = createCompletionSource({ engine, names: schema, loadColumns });
  return [
    new LanguageSupport(language),
    dialect.language.data.of({ autocomplete: keywords }),
    dialect.language.data.of({ autocomplete }),
  ];
}
