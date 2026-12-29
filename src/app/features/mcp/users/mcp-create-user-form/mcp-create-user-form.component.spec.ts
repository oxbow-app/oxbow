import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { McpCreateUserFormComponent } from './mcp-create-user-form.component';

describe('McpCreateUserFormComponent', () => {
  let fixture: ComponentFixture<McpCreateUserFormComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let created: string[];

  const el = (): HTMLElement => fixture.nativeElement;
  const text = (): string => el().textContent ?? '';
  const input = (): HTMLInputElement => el().querySelector<HTMLInputElement>('input')!;
  const button = (label: string): HTMLButtonElement =>
    [...el().querySelectorAll('button')].find((each) => each.textContent?.trim() === label)!;

  beforeEach(async () => {
    calls = [];
    created = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'preview_mcp_read_only_user') {
        return [
          'CREATE ROLE "oxbow_agent" LOGIN PASSWORD \'********\'',
          'GRANT CONNECT ON DATABASE "shop"',
        ];
      }
      return undefined;
    });
    fixture = TestBed.createComponent(McpCreateUserFormComponent);
    fixture.componentRef.setInput('connectionId', 'c1');
    fixture.componentRef.setInput('connectionName', 'Shop');
    fixture.componentInstance.created.subscribe((user) => created.push(user));
    await fixture.whenStable();
    fixture.detectChanges();
  });

  afterEach(() => clearMocks());

  it('creates the suggested user', async () => {
    expect(input().value).toBe('oxbow_agent');
    button('Create User').click();
    await fixture.whenStable();

    expect(created).toEqual(['oxbow_agent']);
  });

  it('refuses a name the databases would need quoting rules for, and says why', async () => {
    input().value = 'agent-x';
    input().dispatchEvent(new Event('input'));
    button('Create User').click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(created).toEqual([]);
    expect(text()).toContain('letters, digits and underscores');
  });

  it('shows the SQL it would run, with the password hidden, only when asked', async () => {
    expect(calls.some(({ cmd }) => cmd === 'preview_mcp_read_only_user')).toBe(false);

    button('Show SQL').click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(calls).toContainEqual({
      cmd: 'preview_mcp_read_only_user',
      args: { connectionId: 'c1', user: 'oxbow_agent' },
    });
    expect(el().querySelector('pre')?.textContent).toContain("PASSWORD '********'");
  });
});
