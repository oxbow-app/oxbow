import { EngineKind } from '@core/ipc/common/engine-kind';
import { resolveTable } from '@editor/completion/resolve-table';
import { tokenizeSql } from '@editor/completion/tokenize-sql';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { TableLink } from '@editor/models/table-link';

/**
 * The catalog table named at `position` in `sql`, for ⌘-click: the word or quoted name under it, with the
 * schema before it when it is qualified (`sales.orders`). A name followed by a dot is a qualifier (a schema or
 * an alias), not a table; strings and comments name nothing. Undefined when the name is no table of the
 * catalog.
 */
export function tableLinkAt(
  engine: EngineKind,
  sql: string,
  position: number,
  names: SqlSchemaNames,
): TableLink | undefined {
  const tokens = tokenizeSql(engine, sql);
  const at = tokens.findIndex((token) => token.start <= position && position < token.end);
  const token = tokens[at];
  if (token === undefined || (token.kind !== 'word' && token.kind !== 'quoted')) {
    return undefined;
  }
  if (tokens[at + 1]?.text === '.' && tokens[at + 1]?.start === token.end) {
    return undefined;
  }
  const dot = tokens[at - 1];
  const qualifier = tokens[at - 2];
  const qualified =
    dot?.text === '.' &&
    dot.end === token.start &&
    qualifier !== undefined &&
    qualifier.end === dot.start &&
    (qualifier.kind === 'word' || qualifier.kind === 'quoted');
  const table = resolveTable(names, qualified ? qualifier.value : undefined, token.value);
  if (table === undefined) {
    return undefined;
  }
  return { ...table, from: qualified ? qualifier.start : token.start, to: token.end };
}
