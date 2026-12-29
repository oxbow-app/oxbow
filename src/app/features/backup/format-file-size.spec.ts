import { formatFileSize } from './format-file-size';

describe('formatFileSize', () => {
  it('counts small files in bytes', () => {
    expect(formatFileSize(0)).toBe('0 bytes');
    expect(formatFileSize(1)).toBe('1 byte');
    expect(formatFileSize(999)).toBe('999 bytes');
  });

  it('keeps one decimal below ten of a unit', () => {
    expect(formatFileSize(1_234)).toBe('1.2 KB');
    expect(formatFileSize(1_048_576)).toBe('1.0 MB');
  });

  it('rounds from ten of a unit up', () => {
    expect(formatFileSize(34_500_000)).toBe('35 MB');
    expect(formatFileSize(2_500_000_000_000)).toBe('2.5 TB');
  });

  it('moves to the next unit instead of showing a thousand', () => {
    expect(formatFileSize(999_960)).toBe('1.0 MB');
  });
});
