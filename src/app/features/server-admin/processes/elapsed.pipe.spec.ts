import { ElapsedPipe } from './elapsed.pipe';

describe('ElapsedPipe', () => {
  const elapsed = new ElapsedPipe();

  it('shows the two largest units', () => {
    expect([45, 184, 7500, 90000].map((seconds) => elapsed.transform(seconds))).toEqual([
      '45 s',
      '3 min 4 s',
      '2 h 5 min',
      '1 d 1 h',
    ]);
  });

  it('shows nothing when the server gave no time', () => {
    expect(elapsed.transform(null)).toBe('');
  });
});
