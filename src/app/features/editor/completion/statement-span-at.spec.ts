import { ensureSyntaxTree } from '@codemirror/language';
import { PostgreSQL, sql } from '@codemirror/lang-sql';
import { EditorState } from '@codemirror/state';
import { statementSpanAt } from './statement-span-at';

const SCRIPT = "select 1;\nselect * from a where x = 'a;b';\nselect * from b wh";

function spanText(doc: string, pos: number): string {
  const state = EditorState.create({ doc, extensions: [sql({ dialect: PostgreSQL })] });
  ensureSyntaxTree(state, doc.length, 1000);
  const { from, to } = statementSpanAt(state, pos);
  return doc.slice(from, to);
}

describe('statementSpanAt', () => {
  it('is the statement under the cursor, with a semicolon inside a string', () => {
    expect(spanText(SCRIPT, SCRIPT.indexOf('where'))).toBe("select * from a where x = 'a;b';");
  });

  it('reaches the cursor at the end of the last statement being typed', () => {
    expect(spanText(SCRIPT, SCRIPT.length)).toBe('select * from b wh');
  });

  it('takes both neighbours between two statements', () => {
    expect(spanText(SCRIPT, SCRIPT.indexOf('\nselect *'))).toBe('select 1;');
    const gap = 'select 1;\n\n\nselect 2';
    expect(spanText(gap, gap.indexOf('\n\n') + 1)).toBe(gap);
  });

  it('is the whole document while nothing is parsed', () => {
    const state = EditorState.create({ doc: 'select 1; select 2' });
    expect(statementSpanAt(state, 12)).toEqual({ from: 0, to: 18 });
  });
});
