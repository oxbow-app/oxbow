import { describeProblem } from './describe-problem';

describe('describeProblem', () => {
  it('says what is never closed', () => {
    expect(describeProblem({ kind: 'unterminatedString' })).toBe('This string is never closed.');
    expect(describeProblem({ kind: 'unclosedParenthesis' })).toBe(
      'This parenthesis is never closed.',
    );
  });

  it('names a missing table with its schema, and suggests refreshing', () => {
    expect(describeProblem({ kind: 'unknownTable', schema: 'sales', table: 'invoice' })).toBe(
      'Table “sales.invoice” does not exist. If it was just created, refresh the schema.',
    );
    expect(describeProblem({ kind: 'unknownTable', schema: null, table: 'ordrs' })).toContain(
      'Table “ordrs” does not exist.',
    );
  });

  it('lists every table a column was looked for in', () => {
    expect(describeProblem({ kind: 'unknownColumn', column: 'x', tables: ['o'] })).toContain(
      'Column “x” does not exist in o.',
    );
    expect(
      describeProblem({ kind: 'unknownColumn', column: 'x', tables: ['o', 'c', 'i'] }),
    ).toContain('Column “x” does not exist in o, c or i.');
  });

  it('explains an unknown qualifier and an unknown statement', () => {
    expect(describeProblem({ kind: 'unknownQualifier', name: 'x' })).toBe(
      '“x” is not a table or alias of this query.',
    );
    expect(describeProblem({ kind: 'unknownStatement', word: 'SELEC' })).toBe(
      'No statement starts with “SELEC”.',
    );
  });
});
