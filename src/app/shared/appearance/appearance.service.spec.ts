import { TestBed } from '@angular/core/testing';
import { WindowIpcService } from '@core/ipc/app/window-ipc.service';
import { AppearanceService } from './appearance.service';

describe('AppearanceService', () => {
  let themes: (string | null)[];
  const root = document.documentElement;

  beforeEach(() => {
    localStorage.clear();
    themes = [];
    TestBed.configureTestingModule({
      providers: [
        {
          provide: WindowIpcService,
          useValue: { setTheme: async (theme: string | null) => void themes.push(theme) },
        },
      ],
    });
  });

  afterEach(() => {
    root.style.colorScheme = '';
    delete root.dataset['lightTheme'];
    delete root.dataset['darkTheme'];
    localStorage.clear();
  });

  it('starts with what was stored, and follows the system with Mist and Graphite when nothing was', () => {
    TestBed.inject(AppearanceService).start();

    expect(themes).toEqual([null]);
    expect(root.style.colorScheme).toBe('');
    expect(root.dataset['lightTheme']).toBe('mist');
    expect(root.dataset['darkTheme']).toBe('graphite');
  });

  it('applies a choice made in the other window', () => {
    const appearance = TestBed.inject(AppearanceService);
    appearance.start();

    localStorage.setItem('oxbow.appearance', 'light');
    window.dispatchEvent(new StorageEvent('storage', { key: 'oxbow.appearance' }));
    localStorage.setItem('oxbow.light-theme', 'paper');
    window.dispatchEvent(new StorageEvent('storage', { key: 'oxbow.light-theme' }));

    expect(appearance.appearance()).toBe('light');
    expect(root.style.colorScheme).toBe('light');
    expect(themes.at(-1)).toBe('light');
    expect(appearance.lightTheme()).toBe('paper');
    expect(root.dataset['lightTheme']).toBe('paper');
  });

  it('keeps each mode theme for the next start, whatever the appearance', () => {
    const appearance = TestBed.inject(AppearanceService);
    appearance.setLightTheme('paper');
    appearance.setDarkTheme('slate');

    expect(localStorage.getItem('oxbow.light-theme')).toBe('paper');
    expect(localStorage.getItem('oxbow.dark-theme')).toBe('slate');
    expect(root.dataset['lightTheme']).toBe('paper');
    expect(root.dataset['darkTheme']).toBe('slate');
    expect(themes).toEqual([]);
  });

  it('keeps the appearance of 0.13.0 as it is', () => {
    localStorage.setItem('oxbow.appearance', 'dark');
    const appearance = TestBed.inject(AppearanceService);

    expect(appearance.appearance()).toBe('dark');
    expect(appearance.darkTheme()).toBe('graphite');
  });

  describe('splits the single theme choice of an earlier build', () => {
    const migrated = (theme: string): string[] => {
      localStorage.setItem('oxbow.theme', theme);
      const appearance = TestBed.inject(AppearanceService);
      return [appearance.appearance(), appearance.lightTheme(), appearance.darkTheme()];
    };

    it('Match System to System', () => {
      expect(migrated('system')).toEqual(['system', 'mist', 'graphite']);
    });

    it('Mist to Light with Mist', () => {
      expect(migrated('mist')).toEqual(['light', 'mist', 'graphite']);
    });

    it('Chalk to Light with Paper', () => {
      expect(migrated('chalk')).toEqual(['light', 'paper', 'graphite']);
    });

    it('Graphite to Dark with Graphite', () => {
      expect(migrated('graphite')).toEqual(['dark', 'mist', 'graphite']);
    });

    it('Slate to Dark with Slate', () => {
      expect(migrated('slate')).toEqual(['dark', 'mist', 'slate']);
    });

    it('and forgets it', () => {
      migrated('slate');

      expect(localStorage.getItem('oxbow.theme')).toBeNull();
      expect(localStorage.getItem('oxbow.appearance')).toBe('dark');
      expect(localStorage.getItem('oxbow.dark-theme')).toBe('slate');
    });
  });
});
