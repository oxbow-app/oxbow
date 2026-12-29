import { DOCUMENT, DestroyRef, Service, inject, signal } from '@angular/core';
import { WindowIpcService } from '@core/ipc/app/window-ipc.service';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';
import { Appearance } from './appearance';
import { DarkTheme } from './dark-theme';
import { LightTheme } from './light-theme';

const APPEARANCE_KEY = 'oxbow.appearance';
const LIGHT_THEME_KEY = 'oxbow.light-theme';
const DARK_THEME_KEY = 'oxbow.dark-theme';
/** A build that had one theme choice for both modes kept it here; it is read once and split into the three keys. */
const SINGLE_THEME_KEY = 'oxbow.theme';

/**
 * The appearance and the theme of each mode chosen in Settings > General, for every window. They live in
 * `localStorage`, which the main and Settings windows share, so a change in one reaches the other through the
 * `storage` event. Each window applies the appearance twice: `color-scheme` on the root for the page's colors
 * (every token is `light-dark()`), and the window theme for the title bar, the native menus and the system
 * controls. The themes are `data-light-theme` and `data-dark-theme` on the root, which pick the palettes the two
 * sides of the tokens read; both apply at once, so System switches between them with the system.
 */
@Service()
export class AppearanceService {
  private readonly windows = inject(WindowIpcService);
  private readonly document = inject(DOCUMENT);
  private readonly destroyRef = inject(DestroyRef);
  private readonly stored = readStoredChoices();
  private readonly current = signal<Appearance>(this.stored.appearance);
  private readonly currentLightTheme = signal<LightTheme>(this.stored.lightTheme);
  private readonly currentDarkTheme = signal<DarkTheme>(this.stored.darkTheme);

  readonly appearance = this.current.asReadonly();
  readonly lightTheme = this.currentLightTheme.asReadonly();
  readonly darkTheme = this.currentDarkTheme.asReadonly();

  /** Applies the stored choices and follows changes made in another window. Call once per window. */
  start(): void {
    this.apply(this.current());
    this.applyThemes();
    const onStorage = (event: StorageEvent): void => {
      if (event.key === APPEARANCE_KEY) {
        const appearance = readStoredAppearance();
        this.current.set(appearance);
        this.apply(appearance);
      }
      if (event.key === LIGHT_THEME_KEY) {
        this.currentLightTheme.set(readStoredLightTheme());
        this.applyThemes();
      }
      if (event.key === DARK_THEME_KEY) {
        this.currentDarkTheme.set(readStoredDarkTheme());
        this.applyThemes();
      }
    };
    listenUntilDestroyed(this.document.defaultView, 'storage', onStorage, {
      destroyRef: this.destroyRef,
    });
  }

  set(appearance: Appearance): void {
    this.current.set(appearance);
    store(APPEARANCE_KEY, appearance);
    this.apply(appearance);
  }

  setLightTheme(theme: LightTheme): void {
    this.currentLightTheme.set(theme);
    store(LIGHT_THEME_KEY, theme);
    this.applyThemes();
  }

  setDarkTheme(theme: DarkTheme): void {
    this.currentDarkTheme.set(theme);
    store(DARK_THEME_KEY, theme);
    this.applyThemes();
  }

  private apply(appearance: Appearance): void {
    this.document.documentElement.style.colorScheme = appearance === 'system' ? '' : appearance;
    void this.windows.setTheme(appearance === 'system' ? null : appearance).catch(() => undefined);
  }

  private applyThemes(): void {
    const root = this.document.documentElement;
    root.dataset['lightTheme'] = this.currentLightTheme();
    root.dataset['darkTheme'] = this.currentDarkTheme();
  }
}

function store(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Without storage the choice lasts until Oxbow quits, in this window only.
  }
}

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** The stored choices, once any single theme choice is split into them. */
function readStoredChoices(): {
  appearance: Appearance;
  lightTheme: LightTheme;
  darkTheme: DarkTheme;
} {
  migrateSingleTheme();
  return {
    appearance: readStoredAppearance(),
    lightTheme: readStoredLightTheme(),
    darkTheme: readStoredDarkTheme(),
  };
}

function readStoredAppearance(): Appearance {
  const stored = read(APPEARANCE_KEY);
  return stored === 'light' || stored === 'dark' ? stored : 'system';
}

/** Mist unless Paper was chosen, so a missing or unknown value falls back to the default. */
function readStoredLightTheme(): LightTheme {
  return read(LIGHT_THEME_KEY) === 'paper' ? 'paper' : 'mist';
}

/** Graphite unless Slate was chosen, so a missing or unknown value falls back to the default. */
function readStoredDarkTheme(): DarkTheme {
  return read(DARK_THEME_KEY) === 'slate' ? 'slate' : 'graphite';
}

/**
 * Splits the single theme choice into the appearance and the theme of its mode, then forgets it: Match System
 * becomes System, a light theme becomes Light with that theme (Chalk, since replaced, becomes Paper), and a dark
 * theme becomes Dark with that theme.
 */
function migrateSingleTheme(): void {
  const theme = read(SINGLE_THEME_KEY);
  if (theme === null) {
    return;
  }
  if (theme === 'system') {
    store(APPEARANCE_KEY, 'system');
  }
  if (theme === 'mist' || theme === 'chalk') {
    store(APPEARANCE_KEY, 'light');
    store(LIGHT_THEME_KEY, theme === 'chalk' ? 'paper' : 'mist');
  }
  if (theme === 'graphite' || theme === 'slate') {
    store(APPEARANCE_KEY, 'dark');
    store(DARK_THEME_KEY, theme);
  }
  try {
    localStorage.removeItem(SINGLE_THEME_KEY);
  } catch {
    // Read again next start, to the same result.
  }
}
