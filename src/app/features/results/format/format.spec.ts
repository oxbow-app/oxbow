import { formatElapsed } from './format-elapsed';
import { formatRows } from './format-rows';

describe('formatElapsed', () => {
  it('shows milliseconds under a second and seconds from there', () => {
    expect(formatElapsed(0)).toBe('0 ms');
    expect(formatElapsed(84.4)).toBe('84 ms');
    expect(formatElapsed(1240)).toBe('1.24 s');
  });
});

describe('formatRows', () => {
  it('counts rows with the right noun and grouping', () => {
    expect(formatRows(1)).toBe('1 row');
    expect(formatRows(1234)).toBe('1,234 rows');
    expect(formatRows(3, true)).toBe('3 rows affected');
  });
});
