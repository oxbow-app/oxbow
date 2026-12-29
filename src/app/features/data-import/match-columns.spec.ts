import { matchColumns } from './match-columns';

describe('matchColumns', () => {
  it('pairs columns by name, exactly or ignoring case and spaces', () => {
    const choice = matchColumns(
      ['id', 'First Name', 'EMAIL', 'notes'],
      ['id', 'first_name', 'email'],
    );

    expect([...choice]).toEqual([
      ['id', 'id'],
      ['First Name', 'first_name'],
      ['EMAIL', 'email'],
      ['notes', null],
    ]);
  });

  it('keeps what the user chose while the table column exists', () => {
    const previous = new Map([
      ['id', null],
      ['name', 'full_name'],
      ['email', 'gone'],
    ]);

    const choice = matchColumns(['id', 'name', 'email'], ['id', 'full_name', 'email'], previous);

    expect([...choice]).toEqual([
      ['id', null],
      ['name', 'full_name'],
      ['email', 'email'],
    ]);
  });
});
