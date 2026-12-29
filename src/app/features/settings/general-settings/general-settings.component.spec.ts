import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { AppearanceService } from '@shared/appearance/appearance.service';
import { GeneralSettingsComponent } from './general-settings.component';

describe('GeneralSettingsComponent', () => {
  let fixture: ComponentFixture<GeneralSettingsComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];

  const text = (): string => fixture.nativeElement.textContent ?? '';
  const button = (label: string): HTMLButtonElement =>
    [...fixture.nativeElement.querySelectorAll('button')].find(
      (candidate: HTMLButtonElement) => candidate.textContent?.trim() === label,
    )!;
  const settle = async (): Promise<void> => {
    for (let pass = 0; pass < 3; pass++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
  };
  const opened = (): string[] =>
    calls
      .filter((call) => call.cmd === 'plugin:opener|open_url')
      .map((call) => (call.args as { url: string }).url);

  beforeEach(async () => {
    localStorage.clear();
    calls = [];
    mockWindows('settings');
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'plugin:app|version') return '0.2.1';
      if (cmd === 'update_preferences') return { checkAutomatically: true };
      return undefined;
    });
    fixture = TestBed.createComponent(GeneralSettingsComponent);
    await settle();
  });

  afterEach(() => {
    document.documentElement.style.colorScheme = '';
    delete document.documentElement.dataset['lightTheme'];
    delete document.documentElement.dataset['darkTheme'];
    localStorage.clear();
    clearMocks();
  });

  it('shows the version', () => {
    expect(text()).toContain('Version 0.2.1 Beta');
  });

  it('opens the release notes, and a new issue that names the version', async () => {
    button('Release Notes…').click();
    button('Report a Problem…').click();
    // The plugin loads on first use.
    await vi.waitFor(() => expect(opened()).toHaveLength(2));

    const [notes, issue] = opened();
    expect(notes).toBe('https://github.com/oxbow-app/oxbow/releases');
    const url = new URL(issue);
    expect(`${url.origin}${url.pathname}`).toBe('https://github.com/oxbow-app/oxbow/issues/new');
    expect(url.searchParams.get('template')).toBe('bug_report.yml');
    expect(url.searchParams.get('version')).toBe('Oxbow 0.2.1 on macOS');
  });

  it('shows who made Oxbow and its license, and opens the source code', async () => {
    expect(text()).toContain('Created by Diego Inostroza');
    expect(text()).toContain('GNU Affero General Public License v3');

    button('Source Code…').click();
    await vi.waitFor(() => expect(opened()).toEqual(['https://github.com/oxbow-app/oxbow']));
  });

  it('switches to dark and back to the system appearance, and remembers it', async () => {
    const segment = (label: string): HTMLInputElement =>
      [...fixture.nativeElement.querySelectorAll('ox-segmented-control label')]
        .find((candidate: HTMLElement) => candidate.textContent?.trim() === label)!
        .querySelector('input');

    segment('Dark').click();
    await settle();
    expect(document.documentElement.style.colorScheme).toBe('dark');
    expect(localStorage.getItem('oxbow.appearance')).toBe('dark');
    expect(TestBed.inject(AppearanceService).appearance()).toBe('dark');
    await vi.waitFor(() =>
      expect(calls.find((call) => call.cmd === 'plugin:window|set_theme')?.args).toMatchObject({
        value: 'dark',
      }),
    );

    segment('System').click();
    await settle();
    expect(document.documentElement.style.colorScheme).toBe('');
  });

  it('picks the theme of each mode, and remembers it', async () => {
    const choose = async (id: string, value: string): Promise<void> => {
      const select: HTMLSelectElement = fixture.nativeElement.querySelector(`select#${id}`);
      select.value = value;
      select.dispatchEvent(new Event('change'));
      await settle();
    };

    await choose('light-theme', 'paper');
    await choose('dark-theme', 'slate');

    expect(document.documentElement.dataset['lightTheme']).toBe('paper');
    expect(document.documentElement.dataset['darkTheme']).toBe('slate');
    expect(localStorage.getItem('oxbow.light-theme')).toBe('paper');
    expect(localStorage.getItem('oxbow.dark-theme')).toBe('slate');
  });
});
