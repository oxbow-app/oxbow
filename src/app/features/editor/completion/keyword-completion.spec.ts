import { CompletionContext, CompletionResult } from '@codemirror/autocomplete';
import { PostgreSQL } from '@codemirror/lang-sql';
import { EditorState } from '@codemirror/state';
import { keywordCompletion } from './keyword-completion';

async function labels(doc: string): Promise<string[] | null> {
  const pos = doc.indexOf('|');
  const state = EditorState.create({
    doc: doc.replace('|', ''),
    extensions: [PostgreSQL.language],
  });
  const result = (await keywordCompletion(PostgreSQL)(
    new CompletionContext(state, pos, false),
  )) as CompletionResult | null;
  return result === null ? null : result.options.map((option) => option.label);
}

describe('keywordCompletion', () => {
  it('offers upper-case keywords on a bare word', async () => {
    expect(await labels('select * from books where st|')).toContain('START');
  });

  it('offers no keywords on a word after a dot, where only columns belong', async () => {
    expect(await labels('select b.st| from books b')).toBeNull();
    expect(await labels('select b.| from books b')).toBeNull();
  });
});
