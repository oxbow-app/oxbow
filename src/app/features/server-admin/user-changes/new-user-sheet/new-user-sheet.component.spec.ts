import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { UserRef } from '@server-admin/ipc/server-user';
import { NewUserSheetComponent } from './new-user-sheet.component';

describe('NewUserSheetComponent', () => {
  let fixture: ComponentFixture<NewUserSheetComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let created: UserRef[];
  const host = (): HTMLElement => fixture.nativeElement;
  const type = (id: string, value: string): void => {
    const input = host().querySelector<HTMLInputElement>(`#${id}`)!;
    input.value = value;
    input.dispatchEvent(new Event('input'));
  };
  const submit = async (): Promise<void> => {
    host().querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();
  };

  beforeEach(async () => {
    calls = [];
    created = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'preview_user_change') {
        return ["CREATE USER 'report'@'%' IDENTIFIED BY '********'"];
      }
      return null;
    });
    fixture = TestBed.createComponent(NewUserSheetComponent);
    fixture.componentRef.setInput('sessionId', 'admin-1');
    fixture.componentRef.setInput('userHosts', true);
    fixture.componentInstance.created.subscribe((user) => created.push(user));
    await fixture.whenStable();
    fixture.detectChanges();
  });

  afterEach(() => clearMocks());

  it('previews without the password and creates with it', async () => {
    type('new-user-name', 'report');
    type('new-user-password', 'hunter22');
    type('new-user-confirmation', 'hunter22');
    await fixture.whenStable();
    fixture.detectChanges();

    const previews = calls.filter((call) => call.cmd === 'preview_user_change');
    expect(JSON.stringify(previews)).not.toContain('hunter22');
    expect(host().querySelector('pre')?.textContent).toContain("'********'");

    await submit();

    expect(calls).toContainEqual({
      cmd: 'apply_user_change',
      args: {
        sessionId: 'admin-1',
        change: {
          kind: 'create',
          user: { name: 'report', host: '%' },
          password: 'hunter22',
          readOnly: false,
        },
      },
    });
    expect(created).toEqual([{ name: 'report', host: '%' }]);
  });

  it('says which field failed instead of creating', async () => {
    type('new-user-name', 'report-x');
    type('new-user-password', 'one');
    type('new-user-confirmation', 'two');

    await submit();

    expect(calls.some((call) => call.cmd === 'apply_user_change')).toBe(false);
    expect(host().textContent).toContain('letters, digits and underscores');
    expect(host().textContent).toContain('The passwords don’t match.');
  });
});
