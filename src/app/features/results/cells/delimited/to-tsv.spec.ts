import { toTsv } from '@results/cells/delimited/to-tsv';

describe('toTsv', () => {
  it('joins cells with tabs and rows with newlines', () => {
    expect(
      toTsv([
        [
          { type: 'int', value: 1 },
          { type: 'text', value: 'Lucía' },
        ],
        [
          { type: 'int', value: '9007199254740993' },
          { type: 'bool', value: false },
        ],
      ]),
    ).toBe('1\tLucía\n9007199254740993\tfalse');
  });

  it('writes NULL, empty strings and unset inserted values distinctly', () => {
    expect(toTsv([[{ type: 'null' }, { type: 'text', value: '' }, undefined]])).toBe(
      'NULL\t\tDEFAULT',
    );
  });

  it('quotes fields with tabs, newlines or quotes', () => {
    expect(
      toTsv([
        [
          { type: 'text', value: 'a\tb' },
          { type: 'text', value: 'say "hi"\nbye' },
        ],
      ]),
    ).toBe('"a\tb"\t"say ""hi""\nbye"');
  });

  it('copies full values, not the shortened display', () => {
    const long = 'x'.repeat(500);
    const hex = 'ff'.repeat(100);
    expect(
      toTsv([
        [
          { type: 'json', value: long },
          { type: 'bytes', value: hex },
        ],
      ]),
    ).toBe(`${long}\t${hex}`);
  });
});
