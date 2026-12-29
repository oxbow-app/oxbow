import { Component } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { McpStatus } from '@mcp/ipc/mcp-status';
import statusFixture from '@core/ipc/testing/fixtures/mcp-status.json';
import { GeneralSettingsComponent } from '@settings/general-settings/general-settings.component';
import { SettingsWindowComponent } from './settings-window.component';

const STATUS = statusFixture[0] as McpStatus;

/** General's own tests cover it; here it only has to show where it goes. */
@Component({ selector: 'app-general-settings', template: '<h2>General</h2>' })
class GeneralStubComponent {}

describe('SettingsWindowComponent', () => {
  let fixture: ComponentFixture<SettingsWindowComponent>;

  const el = (): HTMLElement => fixture.nativeElement;
  const text = (): string => el().textContent ?? '';
  const settle = async (): Promise<void> => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  /** Opens a page from the sidebar, by its name there. */
  const pick = async (name: string): Promise<void> => {
    [...el().querySelectorAll<HTMLElement>('.sidebar .side-item')]
      .find((item) => item.querySelector('.item-name')?.textContent?.trim() === name)!
      .click();
    await settle();
  };
  const current = (): string | undefined =>
    el().querySelector('.side-item[aria-current="page"] .item-name')?.textContent?.trim();

  async function open(status: McpStatus): Promise<void> {
    mockIPC(
      (cmd) => {
        if (cmd === 'mcp_status') return status;
        if (cmd === 'list_mcp_activity') return [];
        if (cmd === 'check_mcp_login') return null;
        return undefined;
      },
      { shouldMockEvents: true },
    );
    TestBed.overrideComponent(SettingsWindowComponent, {
      remove: { imports: [GeneralSettingsComponent] },
      add: { imports: [GeneralStubComponent] },
    });
    fixture = TestBed.createComponent(SettingsWindowComponent);
    await settle();
  }

  afterEach(async () => {
    fixture.destroy();
    TestBed.resetTestingModule();
    await new Promise((resolve) => setTimeout(resolve));
    clearMocks();
  });

  it('opens on General, with the Agents pages under it in the sidebar', async () => {
    await open(STATUS);

    expect(current()).toBe('General');
    expect(el().querySelector('app-general-settings')).not.toBeNull();
    const names = [...el().querySelectorAll('.side-item .item-name')].map((name) =>
      name.textContent?.trim(),
    );
    expect(names).toEqual(['General', 'Apps', 'Activity', 'Bookshop', 'Production']);
  });

  it('says what each connection shares and how many apps have Oxbow', async () => {
    await open(STATUS);

    const levels = [...el().querySelectorAll('.connections .item-meta')].map((level) =>
      level.textContent?.trim(),
    );
    expect(levels).toEqual(['Read Only', 'Not shared']);
    expect(text()).toContain('1 added');
  });

  it('opens the page picked in the sidebar', async () => {
    await open(STATUS);

    await pick('Production');
    expect(current()).toBe('Production');
    expect(el().querySelector('app-mcp-settings h2')?.textContent).toBe('Production');

    await pick('Apps');
    expect(el().querySelector('app-mcp-install')).not.toBeNull();
    expect(el().querySelector('app-general-settings')).toBeNull();
  });

  it('opens the first connection when the main window asks for Agents', async () => {
    await open(STATUS);

    await emit('settings-pane', 'mcp');
    await settle();

    expect(current()).toBe('Bookshop');

    await pick('General');
    await emit('settings-pane', 'mcp');
    await settle();
    expect(current()).toBe('Bookshop');
  });

  it('says there are no saved connections', async () => {
    await open({ ...STATUS, connections: [] });

    expect(text()).toContain('No saved connections');
    expect(el().querySelector('.connections')).toBeNull();
  });
});
