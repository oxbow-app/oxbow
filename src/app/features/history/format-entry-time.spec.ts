import { formatEntryTime } from './format-entry-time';

const at = (year: number, month: number, day: number, hour: number, minute: number, second = 0) =>
  new Date(year, month - 1, day, hour, minute, second).getTime();

describe('formatEntryTime', () => {
  const now = at(2026, 10, 22, 15, 30, 0);

  it('says just now within the first minute', () => {
    expect(formatEntryTime(now, now - 59_000, 'en-US')).toBe('Just now');
    expect(formatEntryTime(now, now + 5_000, 'en-US')).toBe('Just now');
  });

  it('counts minutes within the first hour', () => {
    expect(formatEntryTime(now, at(2026, 10, 22, 15, 25), 'en-US')).toBe('5 min ago');
    expect(formatEntryTime(now, at(2026, 10, 22, 14, 31), 'en-US')).toBe('59 min ago');
  });

  it('gives the clock time for earlier today', () => {
    expect(formatEntryTime(now, at(2026, 10, 22, 9, 5), 'en-US')).toBe('09:05');
  });

  it('says yesterday, including late last night', () => {
    expect(formatEntryTime(now, at(2026, 10, 21, 14, 3), 'en-US')).toBe('Yesterday 14:03');
    expect(formatEntryTime(at(2026, 10, 22, 0, 10), at(2026, 10, 21, 23, 50), 'en-US')).toBe(
      '20 min ago',
    );
    expect(formatEntryTime(at(2026, 10, 22, 8, 0), at(2026, 10, 21, 23, 50), 'en-US')).toBe(
      'Yesterday 23:50',
    );
  });

  it('gives the date for older entries', () => {
    expect(formatEntryTime(now, at(2026, 10, 19, 14, 3), 'en-US')).toBe('Oct 19, 14:03');
  });
});
