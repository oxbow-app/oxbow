import { DOCUMENT, Service, computed, effect, inject } from '@angular/core';
import { StoredPreference } from '@shared/preferences/stored-preference';
import { storedNumber } from '@shared/preferences/stored-number';
import {
  CODE_FONT_SIZES,
  DEFAULT_EDITOR_FONT_SIZE,
  DEFAULT_GRID_FONT_SIZE,
} from './code-font-sizes';
import { CODE_FONTS } from './code-fonts';

/**
 * The font of code (the SQL editor, the results grid and every other monospaced text) and the text sizes of the
 * editor and the grid, chosen in Settings > General, in every window. They reach the page as CSS variables on the
 * root: `--font-mono-chosen` goes in front of the system's monospaced fonts in `--font-mono`, and `--text-editor` and
 * `--text-grid` size the editor and the grid (its rows grow with them).
 */
@Service()
export class CodeFontService {
  private readonly root = inject(DOCUMENT).documentElement;
  private readonly familyPreference = new StoredPreference('oxbow.codeFont', (stored) =>
    stored !== null && CODE_FONTS.includes(stored) ? stored : null,
  );
  private readonly editorPreference = new StoredPreference(
    'oxbow.editorFontSize',
    storedNumber(CODE_FONT_SIZES, DEFAULT_EDITOR_FONT_SIZE),
  );
  private readonly gridPreference = new StoredPreference(
    'oxbow.gridFontSize',
    storedNumber(CODE_FONT_SIZES, DEFAULT_GRID_FONT_SIZE),
  );

  /** The chosen font, or null for the system's monospaced one. */
  readonly family = this.familyPreference.value;
  readonly editorSize = this.editorPreference.value;
  readonly gridSize = this.gridPreference.value;
  /** True while the font and both sizes are the ones Oxbow starts with. */
  readonly isDefault = computed(
    () =>
      this.family() === null &&
      this.editorSize() === DEFAULT_EDITOR_FONT_SIZE &&
      this.gridSize() === DEFAULT_GRID_FONT_SIZE,
  );

  constructor() {
    effect(() => {
      const family = this.family();
      if (family === null) {
        this.root.style.removeProperty('--font-mono-chosen');
        return;
      }
      this.root.style.setProperty('--font-mono-chosen', `"${family}",`);
    });
    effect(() => this.root.style.setProperty('--text-editor', `${this.editorSize()}px`));
    effect(() => this.root.style.setProperty('--text-grid', `${this.gridSize()}px`));
  }

  /** Uses `family`, or the system's monospaced font for null. */
  setFamily(family: string | null): void {
    this.familyPreference.set(family);
  }

  setEditorSize(size: number): void {
    this.editorPreference.set(size);
  }

  setGridSize(size: number): void {
    this.gridPreference.set(size);
  }

  /** Goes back to the system's monospaced font and the sizes Oxbow starts with. */
  restoreDefaults(): void {
    this.familyPreference.reset();
    this.editorPreference.reset();
    this.gridPreference.reset();
  }
}
