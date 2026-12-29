import { homeRelativePath } from './home-relative-path';

describe('homeRelativePath', () => {
  it('writes the home folder as ~', () => {
    expect(homeRelativePath('/Users/me/Documents/Oxbow Backups', '/Users/me')).toBe(
      '~/Documents/Oxbow Backups',
    );
    expect(homeRelativePath('/Users/me', '/Users/me/')).toBe('~');
  });

  it('leaves other paths as they are', () => {
    expect(homeRelativePath('/Users/meg/Documents', '/Users/me')).toBe('/Users/meg/Documents');
    expect(homeRelativePath('/Volumes/Backups', '/Users/me')).toBe('/Volumes/Backups');
    expect(homeRelativePath('/Users/me/Documents', null)).toBe('/Users/me/Documents');
    expect(homeRelativePath('C:\\Users\\me\\Documents', 'C:\\Users\\me')).toBe(
      'C:\\Users\\me\\Documents',
    );
  });
});
