import { GridValue } from '@shared/cells/grid-value';
import { toCsv } from '@results/cells/delimited/to-csv';
import { withHeaders } from '@results/cells/delimited/with-headers';

describe('toCsv', () => {
  it('joins cells with commas and rows with newlines', () => {
    expect(
      toCsv([
        [
          { type: 'int', value: 1 },
          { type: 'text', value: 'Lucía' },
        ],
        [
          { type: 'int', value: 2 },
          { type: 'bool', value: false },
        ],
      ]),
    ).toBe('1,Lucía\n2,false');
  });

  it('leaves NULL and unset values empty, and writes an empty string as two quotes', () => {
    expect(toCsv([[{ type: 'null' }, { type: 'text', value: '' }, undefined]])).toBe(',"",');
  });

  it('quotes fields with commas, quotes or line breaks', () => {
    expect(
      toCsv([
        [
          { type: 'text', value: 'a,b' },
          { type: 'text', value: 'say "hi"\nbye' },
          { type: 'text', value: 'tab\there' },
        ],
      ]),
    ).toBe('"a,b","say ""hi""\nbye",tab\there');
  });
});

describe('withHeaders', () => {
  const rows: GridValue[][] = [
    [
      { type: 'int', value: 1 },
      { type: 'text', value: 'a' },
    ],
  ];

  it('puts a row of names first', () => {
    expect(withHeaders(rows, ['id', 'name'], false)).toEqual([
      [
        { type: 'text', value: 'id' },
        { type: 'text', value: 'name' },
      ],
      ...rows,
    ]);
  });

  it('puts each name in front of its line when transposed', () => {
    expect(withHeaders(rows, ['id'], true)).toEqual([[{ type: 'text', value: 'id' }, ...rows[0]]]);
  });
});
