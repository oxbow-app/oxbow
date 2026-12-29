import { Row } from '@core/ipc/common/row';
import { selectionSummaryFor } from '@result-status/selection-summary/selection-summary-for';

const int = (value: number | string) => ({ type: 'int', value }) as const;
const decimal = (value: string) => ({ type: 'decimal', value }) as const;
const float = (value: number | 'NaN') => ({ type: 'float', value }) as const;
const text = (value: string) => ({ type: 'text', value }) as const;
const NULL = { type: 'null' } as const;

describe('selectionSummaryFor', () => {
  const rows: Row[] = [
    [int(1), text('a'), decimal('1.10')],
    [int(2), text('b'), decimal('2.205')],
    [int(4), NULL, decimal('-0.5')],
  ];

  it('says nothing about a single cell', () => {
    expect(selectionSummaryFor(rows, { top: 0, bottom: 0, left: 0, right: 0 })).toBeNull();
    expect(selectionSummaryFor(rows, null)).toBeNull();
  });

  it('adds up integers, with an exact average', () => {
    expect(selectionSummaryFor(rows, { top: 0, bottom: 2, left: 0, right: 0 })).toEqual({
      count: 3,
      numbers: { sum: '7', avg: '2.333333', min: '1', max: '4' },
    });
  });

  it('keeps decimals exact', () => {
    expect(selectionSummaryFor(rows, { top: 0, bottom: 2, left: 2, right: 2 })).toEqual({
      count: 3,
      numbers: { sum: '2.805', avg: '0.935', min: '-0.5', max: '2.205' },
    });
  });

  it('only counts a selection with text, leaving NULLs out', () => {
    expect(selectionSummaryFor(rows, { top: 0, bottom: 2, left: 0, right: 1 })).toEqual({
      count: 5,
      numbers: null,
    });
  });

  it('adds integers beyond the safe range without rounding', () => {
    const big: Row[] = [[int('9007199254740993')], [int(1)]];

    expect(selectionSummaryFor(big, { top: 0, bottom: 1, left: 0, right: 0 })?.numbers?.sum).toBe(
      '9007199254740994',
    );
  });

  it('uses floating point once a float is selected, and gives up on NaN', () => {
    const floats: Row[] = [[float(0.5)], [int(2)], [float('NaN')]];

    expect(selectionSummaryFor(floats, { top: 0, bottom: 1, left: 0, right: 0 })?.numbers).toEqual({
      sum: '2.5',
      avg: '1.25',
      min: '0.5',
      max: '2',
    });
    expect(
      selectionSummaryFor(floats, { top: 0, bottom: 2, left: 0, right: 0 })?.numbers,
    ).toBeNull();
  });

  it('leaves out rows being inserted past the loaded ones', () => {
    expect(selectionSummaryFor(rows, { top: 1, bottom: 5, left: 0, right: 0 })?.count).toBe(2);
  });
});
