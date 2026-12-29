import { TestBed } from '@angular/core/testing';
import { KeyboardShortcutsSheetComponent } from '@keyboard-shortcuts/keyboard-shortcuts-sheet/keyboard-shortcuts-sheet.component';
import { Platform } from '@shared/platform/platform';
import { PLATFORM } from '@shared/platform/platform.token';

describe('KeyboardShortcutsSheetComponent', () => {
  const render = async (platform: Platform) => {
    TestBed.configureTestingModule({ providers: [{ provide: PLATFORM, useValue: platform }] });
    const fixture = TestBed.createComponent(KeyboardShortcutsSheetComponent);
    await fixture.whenStable();
    return fixture;
  };
  const keyOf = (host: HTMLElement, action: string) =>
    [...host.querySelectorAll('dl > div')]
      .find((row) => row.querySelector('dt')?.textContent === action)
      ?.querySelector('kbd')?.textContent;

  it('writes the keys of macOS with its symbols', async () => {
    const host = (await render('macos')).nativeElement as HTMLElement;

    expect(keyOf(host, 'Run All')).toBe('⇧⌘↵');
    expect(keyOf(host, 'History')).toBe('⌘Y');
  });

  it('writes the keys of Windows and Linux, with those that differ there', async () => {
    const host = (await render('windows')).nativeElement as HTMLElement;

    expect(keyOf(host, 'Run All')).toBe('Ctrl+Shift+Enter');
    expect(keyOf(host, 'History')).toBe('Ctrl+H');
    expect(keyOf(host, 'Transpose')).toBe('Ctrl+Shift+T');
  });

  it('asks to close from Done', async () => {
    const fixture = await render('macos');
    const dismissed = vi.fn();
    fixture.componentInstance.dismissed.subscribe(dismissed);

    (fixture.nativeElement as HTMLElement)
      .querySelector<HTMLButtonElement>('[sheetActions] button')
      ?.click();

    expect(dismissed).toHaveBeenCalledOnce();
  });
});
