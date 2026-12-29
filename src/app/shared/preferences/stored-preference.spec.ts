import { TestBed } from '@angular/core/testing';
import { StoredPreference } from '@shared/preferences/stored-preference';

describe('StoredPreference', () => {
  const key = 'oxbow.test-preference';
  const parse = (stored: string | null) => stored ?? 'default';
  const create = <T>(parseStored: (stored: string | null) => T) =>
    TestBed.runInInjectionContext(() => new StoredPreference(key, parseStored));

  afterEach(() => localStorage.removeItem(key));

  it('reads what is stored, and the default when nothing is', () => {
    expect(create(parse).value()).toBe('default');
    localStorage.setItem(key, 'kept');
    expect(create(parse).value()).toBe('kept');
  });

  it('follows a value another window stores', () => {
    const preference = create(parse);
    localStorage.setItem(key, 'elsewhere');
    window.dispatchEvent(new StorageEvent('storage', { key }));

    expect(preference.value()).toBe('elsewhere');
  });

  it('removes the entry for null, so the default applies again', () => {
    const preference = create<string | null>((stored) => stored);
    preference.set('chosen');
    preference.set(null);

    expect(localStorage.getItem(key)).toBeNull();
    expect(preference.value()).toBeNull();
  });

  it('goes back to the default on reset, and forgets what was stored', () => {
    const preference = create(parse);
    preference.set('chosen');
    preference.reset();

    expect(localStorage.getItem(key)).toBeNull();
    expect(preference.value()).toBe('default');
  });
});
