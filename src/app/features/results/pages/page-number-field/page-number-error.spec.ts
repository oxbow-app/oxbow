import { pageNumberError } from '@results/pages/page-number-field/page-number-error';
import { pageCountFor } from '@results/pages/page-count-for';

describe('pageNumberError', () => {
  it('accepts a page within the count', () => {
    expect(pageNumberError(1, 120)).toBeNull();
    expect(pageNumberError(120, 120)).toBeNull();
  });

  it('accepts any page from 1 while the count is unknown', () => {
    expect(pageNumberError(5000, null)).toBeNull();
  });

  it('says how many pages there are past the last one', () => {
    expect(pageNumberError(121, 1200)).toBeNull();
    expect(pageNumberError(1201, 1200)).toBe('There are 1,200 pages.');
    expect(pageNumberError(2, 1)).toBe('There is only 1 page.');
  });

  it('rejects an empty field, zero, negatives and fractions', () => {
    expect(pageNumberError(null, 10)).toBe('Enter a page number.');
    expect(pageNumberError(Number.NaN, 10)).toBe('Enter a page number.');
    expect(pageNumberError(0, 10)).toBe('Pages are numbered from 1.');
    expect(pageNumberError(-3, 10)).toBe('Pages are numbered from 1.');
    expect(pageNumberError(2.5, 10)).toBe('Pages are numbered from 1.');
  });
});

describe('pageCountFor', () => {
  it('rounds a partial last page up', () => {
    expect(pageCountFor(12001, 100)).toBe(121);
    expect(pageCountFor(12000, 100)).toBe(120);
  });

  it('gives an empty table its one page', () => {
    expect(pageCountFor(0, 100)).toBe(1);
  });
});
