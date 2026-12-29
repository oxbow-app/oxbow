import { applyPrompt } from '@diagram/changes/apply-prompt';
import { countDrops } from '@diagram/changes/count-drops';

describe('applyPrompt', () => {
  it('asks nothing when no table or column is dropped', () => {
    expect(applyPrompt({ tables: 0, columns: 0 }, true)).toBeNull();
  });

  it('names what is dropped', () => {
    expect(applyPrompt({ tables: 1, columns: 0 }, true)).toEqual({
      heading: 'Drop 1 table?',
      message: 'The data in it is deleted and can’t be recovered.',
    });
    expect(applyPrompt({ tables: 2, columns: 3 }, true)?.heading).toBe(
      'Drop 2 tables and 3 columns?',
    );
  });

  it('warns that an engine without transactional DDL keeps the changes before a failure', () => {
    expect(applyPrompt({ tables: 0, columns: 1 }, false)?.message).toContain(
      'the changes before it stay applied',
    );
  });
});

describe('countDrops', () => {
  it('counts dropped tables and columns only', () => {
    expect(
      countDrops([
        { kind: 'dropTable', table: 'a' },
        { kind: 'dropColumn', table: 'b', column: 'c' },
        { kind: 'dropIndex', table: 'b', name: 'i' },
      ]),
    ).toEqual({ tables: 1, columns: 1 });
  });
});
