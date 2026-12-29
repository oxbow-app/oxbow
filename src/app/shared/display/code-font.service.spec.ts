import { TestBed } from '@angular/core/testing';
import { CodeFontService } from '@shared/display/code-font.service';

const KEYS = ['oxbow.codeFont', 'oxbow.editorFontSize', 'oxbow.gridFontSize'];
const root = document.documentElement.style;

describe('CodeFontService', () => {
  beforeEach(() => KEYS.forEach((key) => localStorage.removeItem(key)));
  afterEach(() => {
    KEYS.forEach((key) => localStorage.removeItem(key));
    ['--font-mono-chosen', '--text-editor', '--text-grid'].forEach((name) =>
      root.removeProperty(name),
    );
  });

  it('starts at the token sizes with the system font', () => {
    const fonts = TestBed.inject(CodeFontService);
    TestBed.tick();

    expect(fonts.family()).toBeNull();
    expect(root.getPropertyValue('--text-editor')).toBe('14px');
    expect(root.getPropertyValue('--text-grid')).toBe('13px');
    expect(root.getPropertyValue('--font-mono-chosen')).toBe('');
  });

  it('puts the chosen font first and sizes the editor and the grid, and keeps them', () => {
    const fonts = TestBed.inject(CodeFontService);
    fonts.setFamily('JetBrains Mono');
    fonts.setEditorSize(16);
    fonts.setGridSize(12);
    TestBed.tick();

    expect(root.getPropertyValue('--font-mono-chosen')).toBe('"JetBrains Mono",');
    expect(root.getPropertyValue('--text-editor')).toBe('16px');
    expect(root.getPropertyValue('--text-grid')).toBe('12px');
    expect(localStorage.getItem('oxbow.codeFont')).toBe('JetBrains Mono');

    fonts.setFamily(null);
    TestBed.tick();
    expect(root.getPropertyValue('--font-mono-chosen')).toBe('');
    expect(localStorage.getItem('oxbow.codeFont')).toBeNull();
  });

  it('ignores a stored font or size it does not offer', () => {
    localStorage.setItem('oxbow.codeFont', 'Comic Sans MS');
    localStorage.setItem('oxbow.gridFontSize', '99');
    const fonts = TestBed.inject(CodeFontService);

    expect(fonts.family()).toBeNull();
    expect(fonts.gridSize()).toBe(13);
  });

  it('restores the system font and the starting sizes', () => {
    const fonts = TestBed.inject(CodeFontService);
    expect(fonts.isDefault()).toBe(true);
    fonts.setFamily('Menlo');
    fonts.setEditorSize(18);
    fonts.setGridSize(16);
    expect(fonts.isDefault()).toBe(false);

    fonts.restoreDefaults();
    TestBed.tick();

    expect(fonts.isDefault()).toBe(true);
    expect(fonts.family()).toBeNull();
    expect(root.getPropertyValue('--text-editor')).toBe('14px');
    expect(root.getPropertyValue('--text-grid')).toBe('13px');
    KEYS.forEach((key) => expect(localStorage.getItem(key)).toBeNull());
  });
});
