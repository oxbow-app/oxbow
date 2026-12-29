import { toParameterCells } from '@query-parameters/to-parameter-cells';

describe('toParameterCells', () => {
  it('sends text as text, untouched', () => {
    expect(toParameterCells([{ name: 'a', type: 'text', value: " 'x' " }])).toEqual({
      a: { type: 'text', value: " 'x' " },
    });
  });

  it('sends a safe integer as an integer and any other number as an exact decimal', () => {
    expect(
      toParameterCells([
        { name: 'small', type: 'number', value: ' 42 ' },
        { name: 'big', type: 'number', value: '9007199254740993' },
        { name: 'fraction', type: 'number', value: '0.1' },
      ]),
    ).toEqual({
      small: { type: 'int', value: 42 },
      big: { type: 'decimal', value: '9007199254740993' },
      fraction: { type: 'decimal', value: '0.1' },
    });
  });

  it('sends NULL whatever the text says', () => {
    expect(toParameterCells([{ name: 'a', type: 'null', value: 'ignored' }])).toEqual({
      a: { type: 'null' },
    });
  });
});
