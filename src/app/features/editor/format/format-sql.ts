import { EngineKind } from '@core/ipc/common/engine-kind';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';

/** A MySQL client `DELIMITER xx` line; the first word after it is the new terminator. */
const DELIMITER_LINE = /^[ \t]*delimiter[ \t]+(\S+)[^\n]*$/gim;

/**
 * Lays `sql` out one clause per line with two-space indents, in the engine's dialect. Keyword case is kept
 * as typed: upper-casing could change a MySQL table named like a keyword (table names are case-sensitive on
 * Linux servers). Leading and trailing whitespace is kept, so a formatted selection or document does not
 * shift what surrounds it. Rejects when the text is not SQL the formatter can read.
 *
 * In MySQL, `DELIMITER` lines are client commands the formatter does not know (it would glue `DELIMITER ;;`
 * into `DELIMITER;` and break the script): they and the statements under a custom delimiter are kept as
 * written, and only the parts under the default `;` are formatted.
 *
 * `sql-formatter` loads on first use, so it stays out of the initial bundle.
 */
export async function formatSql(engine: EngineKind, sql: string): Promise<string> {
  const body = sql.trim();
  if (body === '') {
    return sql;
  }
  const { format } = await import('sql-formatter');
  const traits = ENGINE_TRAITS[engine];
  const formatPart = (part: string) =>
    format(part, {
      language: traits.formatterLanguage,
      tabWidth: 2,
      keywordCase: 'preserve',
      linesBetweenQueries: 1,
      expressionWidth: 100,
    });
  const formatted = traits.delimiterCommands
    ? formatAroundDelimiters(body, formatPart)
    : formatPart(body);
  const start = sql.length - sql.trimStart().length;
  const end = sql.trimEnd().length;
  return sql.slice(0, start) + formatted + sql.slice(end);
}

/** Formats the parts of a MySQL script under the default `;` delimiter and keeps the rest verbatim. */
function formatAroundDelimiters(script: string, formatPart: (part: string) => string): string {
  const pieces: string[] = [];
  let delimiter = ';';
  let from = 0;
  const pushPart = (part: string) => {
    const trimmed = part.trim();
    if (trimmed !== '') {
      pieces.push(delimiter === ';' ? formatPart(trimmed) : trimmed);
    }
  };
  for (const match of script.matchAll(DELIMITER_LINE)) {
    // Like the mysql client, `DELIMITER` is a command only where a statement starts: a column named
    // `delimiter` inside a statement is SQL.
    const before = script.slice(from, match.index).replace(/(?:--|#)[^\n]*$/gm, '').trim();
    if (before !== '' && !before.endsWith(delimiter)) {
      continue;
    }
    pushPart(script.slice(from, match.index));
    pieces.push(match[0].trim());
    delimiter = match[1];
    from = match.index + match[0].length;
  }
  pushPart(script.slice(from));
  return pieces.join('\n');
}
