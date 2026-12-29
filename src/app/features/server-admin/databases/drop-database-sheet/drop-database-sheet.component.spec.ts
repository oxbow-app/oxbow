import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { DropDatabaseSheetComponent } from './drop-database-sheet.component';

describe('DropDatabaseSheetComponent', () => {
  let fixture: ComponentFixture<DropDatabaseSheetComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let dropped: number;
  const host = (): HTMLElement => fixture.nativeElement;

  async function render(readOnly = false): Promise<void> {
    fixture = TestBed.createComponent(DropDatabaseSheetComponent);
    fixture.componentRef.setInput('sessionId', 'session-1');
    fixture.componentRef.setInput('readOnly', readOnly);
    fixture.componentRef.setInput('databases', [
      { name: 'oxbow', isSystem: false, isCurrent: true },
      { name: 'old', isSystem: false, isCurrent: false },
      { name: 'postgres', isSystem: true, isCurrent: false },
    ]);
    fixture.componentInstance.dropped.subscribe(() => dropped++);
    await fixture.whenStable();
    fixture.detectChanges();
  }

  const fill = async (name: string, typed: string): Promise<void> => {
    const select = host().querySelector<HTMLSelectElement>('#drop-database-name')!;
    select.value = name;
    select.dispatchEvent(new Event('input'));
    select.dispatchEvent(new Event('change'));
    const input = host().querySelector<HTMLInputElement>('#drop-database-confirmation')!;
    input.value = typed;
    input.dispatchEvent(new Event('input'));
    host().querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();
  };

  beforeEach(() => {
    calls = [];
    dropped = 0;
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'preview_database_change' ? ['DROP DATABASE "old"'] : null;
    });
  });

  afterEach(() => clearMocks());

  it('offers neither the database in use nor the server’s own', async () => {
    await render();

    const names = [...host().querySelectorAll<HTMLOptionElement>('#drop-database-name option')]
      .filter((option) => !option.disabled)
      .map((option) => option.value);
    expect(names).toEqual(['old']);
  });

  it('drops only once the name is typed again', async () => {
    await render();

    await fill('old', 'ol');
    const early = calls.some((call) => call.cmd === 'apply_database_change');
    await fill('old', 'old');

    expect(early).toBe(false);
    expect(calls).toContainEqual({
      cmd: 'apply_database_change',
      args: { sessionId: 'session-1', change: { kind: 'drop', name: 'old' } },
    });
    expect(dropped).toBe(1);
  });

  it('says why a read-only connection cannot drop', async () => {
    await render(true);

    expect(host().querySelector<HTMLButtonElement>('button[type="submit"]')?.disabled).toBe(true);
    expect(host().textContent).toContain('read only');
  });
});
