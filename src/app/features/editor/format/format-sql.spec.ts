import { formatSql } from './format-sql';

describe('formatSql', () => {
  it('puts each clause on its own line with two-space indents', async () => {
    expect(await formatSql('postgres', 'select a, b from t where a = 1 and b = 2 order by a')).toBe(
      'select\n  a,\n  b\nfrom\n  t\nwhere\n  a = 1\n  and b = 2\norder by\n  a',
    );
  });

  it('keeps the case of keywords and identifiers', async () => {
    expect(await formatSql('postgres', 'SELECT User FROM Orders')).toBe(
      'SELECT\n  User\nFROM\n  Orders',
    );
    expect(await formatSql('mySql', 'select `Name` from Orders')).toBe(
      'select\n  `Name`\nfrom\n  Orders',
    );
  });

  it('keeps leading and trailing whitespace', async () => {
    expect(await formatSql('postgres', '\n\n  select 1  \n')).toBe('\n\n  select\n  1  \n');
  });

  it('separates statements with one blank line', async () => {
    expect(await formatSql('postgres', 'select 1; select 2;')).toBe('select\n  1;\n\nselect\n  2;');
  });

  it('understands PostgreSQL casts, arrays and $1 parameters', async () => {
    const formatted = await formatSql(
      'postgres',
      'select a::int, b[1], $1 from t where c = any($2)',
    );
    expect(formatted).toContain('a::int');
    expect(formatted).toContain('b[1]');
    expect(formatted).toContain('$1');
  });

  it('understands MySQL backticks and ? parameters', async () => {
    const formatted = await formatSql('mySql', 'select `a` from `t` where `b` = ? limit 1');
    expect(formatted).toContain('`a`');
    expect(formatted).toContain('= ?');
  });

  it('keeps MySQL DELIMITER lines and the statements under a custom delimiter as written', async () => {
    const procedure = 'CREATE PROCEDURE p() BEGIN SELECT 1; SELECT 2; END;;';
    const formatted = await formatSql(
      'mySql',
      `select a from t;\nDELIMITER ;;\n${procedure}\nDELIMITER ;\nselect b from u;`,
    );
    expect(formatted).toBe(
      `select\n  a\nfrom\n  t;\nDELIMITER ;;\n${procedure}\nDELIMITER ;\nselect\n  b\nfrom\n  u;`,
    );
  });

  it('formats a MySQL column named delimiter like any other column', async () => {
    expect(
      await formatSql('mySql', 'create table t (\n  id int,\n  delimiter varchar(10)\n);'),
    ).toBe('create table t (id int, delimiter varchar(10));');
  });

  it('still reads DELIMITER after a statement that ends in a comment', async () => {
    const formatted = await formatSql(
      'mySql',
      'select 1; -- one\nDELIMITER ;;\nselect 2;;\nDELIMITER ;',
    );
    expect(formatted).toContain('\nDELIMITER ;;\nselect 2;;\nDELIMITER ;');
  });

  it('keeps comments', async () => {
    const formatted = await formatSql('postgres', 'select 1 -- one\nfrom t /* t */');
    expect(formatted).toContain('-- one');
    expect(formatted).toContain('/* t */');
  });

  it('leaves blank text alone', async () => {
    expect(await formatSql('postgres', '  \n ')).toBe('  \n ');
    expect(await formatSql('postgres', '')).toBe('');
  });

  it('is stable: formatting formatted SQL changes nothing', async () => {
    const once = await formatSql(
      'postgres',
      'select a,b from t join u on t.id=u.id where x in (1,2,3)',
    );
    expect(await formatSql('postgres', once)).toBe(once);
  });

  it('rejects text the formatter cannot read', async () => {
    await expect(formatSql('postgres', "select 'unterminated")).rejects.toThrow();
  });
});
