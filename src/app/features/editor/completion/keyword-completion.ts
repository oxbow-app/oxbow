import { CompletionSource } from '@codemirror/autocomplete';
import { keywordCompletionSource, SQLDialect } from '@codemirror/lang-sql';

const WORD_BEFORE = /[\p{L}\p{N}_$]*$/u;

/**
 * The dialect's keyword completion, upper case, except on a word right after a dot: `b.st` is a column of `b`
 * (offered by `createCompletionSource`), never a keyword. The dialect's own source only skips the dot itself.
 */
export function keywordCompletion(dialect: SQLDialect): CompletionSource {
  const keywords = keywordCompletionSource(dialect, true);
  return (context) => {
    const word = context.matchBefore(WORD_BEFORE);
    const start = word?.from ?? context.pos;
    if (start > 0 && context.state.sliceDoc(start - 1, start) === '.') {
      return null;
    }
    return keywords(context);
  };
}
