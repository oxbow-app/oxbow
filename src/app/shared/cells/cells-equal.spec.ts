import { cellsEqual } from '@shared/cells/cells-equal';

describe('cellsEqual', () => {
  it('compares type and value', () => {
    expect(cellsEqual({ type: 'text', value: 'a' }, { type: 'text', value: 'a' })).toBe(true);
    expect(cellsEqual({ type: 'text', value: 'a' }, { type: 'text', value: 'b' })).toBe(false);
    expect(cellsEqual({ type: 'text', value: '1' }, { type: 'int', value: 1 })).toBe(false);
  });

  it('treats NULLs as equal and NULL as different from an empty string', () => {
    expect(cellsEqual({ type: 'null' }, { type: 'null' })).toBe(true);
    expect(cellsEqual({ type: 'null' }, { type: 'text', value: '' })).toBe(false);
  });

  it('compares an int given as a number with the same int given as a string', () => {
    expect(cellsEqual({ type: 'int', value: 5 }, { type: 'int', value: '5' })).toBe(true);
  });

  it('compares arrays and other types deeply', () => {
    expect(
      cellsEqual(
        { type: 'array', value: [{ type: 'int', value: 1 }] },
        { type: 'array', value: [{ type: 'int', value: 1 }] },
      ),
    ).toBe(true);
    expect(
      cellsEqual(
        { type: 'array', value: [{ type: 'int', value: 1 }] },
        { type: 'array', value: [] },
      ),
    ).toBe(false);
    expect(
      cellsEqual(
        { type: 'other', value: { typeName: 'inet', text: 'a' } },
        { type: 'other', value: { typeName: 'cidr', text: 'a' } },
      ),
    ).toBe(false);
  });
});
