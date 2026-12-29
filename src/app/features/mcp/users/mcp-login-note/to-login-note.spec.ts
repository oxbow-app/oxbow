import { toLoginNote } from '@mcp/users/mcp-login-note/to-login-note';

describe('toLoginNote', () => {
  const owner = { user: 'diego', writesRows: true, changesTables: true };
  const reader = { user: 'oxbow_reader', writesRows: false, changesTables: false };

  it('warns that a login agents read with can change rows and drop tables, which Oxbow stops', () => {
    expect(toLoginNote(owner, 'readOnly')).toEqual({
      tone: 'warning',
      user: 'diego',
      text: 'who can change rows and drop or alter tables. Oxbow doesn’t let agents do that, and a user with fewer grants has the database refuse it too.',
    });
  });

  it('only notes, without a warning, a login that can change rows on a Read Only connection', () => {
    expect(toLoginNote({ ...owner, changesTables: false }, 'readOnly')).toEqual({
      tone: 'guarded',
      user: 'diego',
      text: 'who can change rows. Oxbow doesn’t let agents do that, and a user with fewer grants has the database refuse it too.',
    });
  });

  it('does not warn about writes on a Read & Write connection, only about dropping tables', () => {
    expect(toLoginNote(owner, 'readWrite').text).toMatch(/^who can drop or alter tables\./);
    expect(toLoginNote({ ...owner, changesTables: false }, 'readWrite')).toEqual({
      tone: 'safe',
      user: 'diego',
      text: 'who can change rows but not drop or alter tables.',
    });
  });

  it('says a select-only login can only read', () => {
    expect(toLoginNote(reader, 'readOnly')).toEqual({
      tone: 'safe',
      user: 'oxbow_reader',
      text: 'who can only read.',
    });
  });

  it('says when roles hide part of the grants', () => {
    expect(toLoginNote({ ...reader, changesTables: null }, 'readOnly').tone).toBe('unknown');
  });

  it('still notes what it knows when roles hide the rest', () => {
    expect(toLoginNote({ ...reader, writesRows: true, changesTables: null }, 'readOnly').tone).toBe(
      'guarded',
    );
  });
});
