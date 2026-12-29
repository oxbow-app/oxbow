import { SqlProblem } from '@editor/ipc/script-check';

/** Errors about names come from the schema Oxbow loaded, which can be older than the database. */
const SCHEMA_HINT = 'If it was just created, refresh the schema.';

/** The message shown when the pointer rests on a marked error. */
export function describeProblem(problem: SqlProblem): string {
  switch (problem.kind) {
    case 'unterminatedString':
      return 'This string is never closed.';
    case 'unterminatedQuotedName':
      return 'This quoted name is never closed.';
    case 'unterminatedComment':
      return 'This comment is never closed.';
    case 'unclosedParenthesis':
      return 'This parenthesis is never closed.';
    case 'unopenedParenthesis':
      return 'This parenthesis closes nothing.';
    case 'unknownStatement':
      return `No statement starts with “${problem.word}”.`;
    case 'unknownSchema':
      return `Schema “${problem.schema}” does not exist. ${SCHEMA_HINT}`;
    case 'unknownTable': {
      const name = problem.schema === null ? problem.table : `${problem.schema}.${problem.table}`;
      return `Table “${name}” does not exist. ${SCHEMA_HINT}`;
    }
    case 'unknownColumn':
      return `Column “${problem.column}” does not exist in ${listOf(problem.tables)}. ${SCHEMA_HINT}`;
    case 'unknownQualifier':
      return `“${problem.name}” is not a table or alias of this query.`;
  }
}

/** `a`, `a or b`, `a, b or c`. */
function listOf(names: readonly string[]): string {
  if (names.length <= 1) {
    return names.join('');
  }
  return `${names.slice(0, -1).join(', ')} or ${names[names.length - 1]}`;
}
