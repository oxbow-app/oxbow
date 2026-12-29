import { ensureSyntaxTree } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { classHighlighter, highlightTree } from '@lezer/highlight';
import { buildSqlLanguage } from './build-sql-language';

function nodeAt(sql: string, word: string, engine: 'postgres' | 'mySql' = 'postgres'): string {
  const state = EditorState.create({ doc: sql, extensions: buildSqlLanguage(engine, undefined) });
  const tree = ensureSyntaxTree(state, state.doc.length, 5000);
  if (tree === null) {
    throw new Error('no tree');
  }
  return tree.resolveInner(sql.indexOf(word) + 1, 1).name;
}

describe('withSqlRoutineBodies', () => {
  it('parses a function body between dollar tags as SQL', () => {
    const sql = 'CREATE FUNCTION f() RETURNS int AS $function$ SELECT 1 $function$ LANGUAGE sql';

    expect(nodeAt(sql, 'SELECT')).toBe('Keyword');
    expect(nodeAt(sql, 'LANGUAGE')).toBe('Keyword');
  });

  it('parses a DO block, keeping its own strings strings', () => {
    const sql = "DO $$ BEGIN EXECUTE $q$ DELETE FROM t $q$; RAISE NOTICE 'done'; END $$";

    expect(nodeAt(sql, 'EXECUTE')).toBe('Keyword');
    expect(nodeAt(sql, "'done'")).toBe('String');
  });

  it('keeps a dollar-quoted value that is not a body a string', () => {
    expect(nodeAt('SELECT $$SELECT 1$$', 'SELECT 1')).toBe('String');
  });

  it('parses a body that is still being typed', () => {
    expect(nodeAt('CREATE FUNCTION f() RETURNS int AS $$ SELECT', 'SELECT')).toBe('Keyword');
  });

  it('highlights the body as SQL and its tags as a string', () => {
    const sql = 'CREATE FUNCTION f() RETURNS int AS $$ SELECT 1 $$';
    const state = EditorState.create({
      doc: sql,
      extensions: buildSqlLanguage('postgres', undefined),
    });
    const tree = ensureSyntaxTree(state, sql.length, 5000);
    const classes: string[] = [];
    if (tree !== null) {
      highlightTree(tree, classHighlighter, (from, to, classNames) => {
        classes.push(`${sql.slice(from, to)}:${classNames}`);
      });
    }

    expect(classes).toContain('SELECT:tok-keyword');
    expect(classes).toContain('1:tok-number');
    expect(classes).toContain('$$:tok-string');
  });
});
