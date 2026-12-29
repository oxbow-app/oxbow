import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { HistoryEntry } from '@history/ipc/history-entry';
import { HistoryPopoverStateService } from '@history/history-popover-state.service';
import { HistoryPopoverComponent } from './history-popover.component';

const ENTRY: HistoryEntry = {
  sql: 'select * from orders',
  connectionId: 'a',
  executedAtMs: Date.now(),
  durationMs: 5,
  rows: 2,
  error: null,
};

@Component({
  imports: [HistoryPopoverComponent],
  template: `<app-history-popover
    [connectionId]="connectionId()"
    (insert)="inserted.push($event)"
    (run)="ran.push($event)"
  />`,
})
class Host {
  readonly connectionId = signal<string | null>('a');
  readonly inserted: string[] = [];
  readonly ran: string[] = [];
}

describe('HistoryPopoverComponent', () => {
  let fixture: ComponentFixture<Host>;
  let host: Host;
  let state: HistoryPopoverStateService;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let shows: number;
  let hides: number;

  const el = (): HTMLElement => fixture.nativeElement;
  const surface = (): HTMLElement => el().querySelector('.surface')!;

  /** jsdom has no Popover API: count the calls, and report the toggle the browser would. */
  function stubPopoverApi(): void {
    shows = 0;
    hides = 0;
    HTMLElement.prototype.showPopover = function () {
      shows++;
    };
    HTMLElement.prototype.hidePopover = function () {
      hides++;
    };
  }

  beforeEach(async () => {
    stubPopoverApi();
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'list_history' ? [ENTRY] : cmd === 'list_connections' ? [] : null;
    });
    fixture = TestBed.createComponent(Host);
    host = fixture.componentInstance;
    state = TestBed.inject(HistoryPopoverStateService);
    await fixture.whenStable();
  });

  afterEach(() => clearMocks());

  it('has a button with the name, shortcut and a tooltip', () => {
    const button = el().querySelector('button')!;

    expect(button.getAttribute('aria-label')).toBe('Query History');
    expect(button.title).toBe('Query History (⌘Y)');
    expect(button.getAttribute('popovertarget')).toBe(surface().id);
  });

  it('shows the popover and mounts the panel only while it is open', async () => {
    expect(el().querySelector('app-history-panel')).toBeNull();

    state.toggle();
    await fixture.whenStable();

    expect(shows).toBe(1);
    expect(el().querySelector('app-history-panel')).not.toBeNull();

    state.close();
    await fixture.whenStable();

    expect(hides).toBe(1);
    expect(el().querySelector('app-history-panel')).toBeNull();
  });

  it('follows the browser when it closes the popover on its own', async () => {
    state.toggle();
    await fixture.whenStable();

    surface().dispatchEvent(Object.assign(new Event('toggle'), { newState: 'closed' }));
    await fixture.whenStable();

    expect(state.isOpen()).toBe(false);
    expect(hides).toBe(0);
  });

  it('closes and reports the statement it inserts', async () => {
    state.toggle();
    await fixture.whenStable();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el().querySelectorAll('.entry')).toHaveLength(1);
    });

    el()
      .querySelector<HTMLElement>('.entry')!
      .dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 0 }));

    await vi.waitFor(() => expect(host.inserted).toEqual(['select * from orders']));
    expect(state.isOpen()).toBe(false);
  });

  it('closes and reports the statement it runs', async () => {
    state.toggle();
    await fixture.whenStable();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el().querySelectorAll('.entry')).toHaveLength(1);
    });

    el()
      .querySelector<HTMLElement>('.entry')!
      .dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));

    await vi.waitFor(() => expect(host.ran).toEqual(['select * from orders']));
    expect(state.isOpen()).toBe(false);
  });

  it('asks for the connection in the list, with this connection first', async () => {
    state.toggle();
    await fixture.whenStable();
    await vi.waitFor(() => expect(calls.some((c) => c.cmd === 'list_history')).toBe(true));

    expect(
      calls
        .filter((c) => c.cmd === 'list_history')
        .map((c) => (c.args as { connectionId: string | null }).connectionId),
    ).toEqual(['a', null]);
  });

  it('clears the history only after confirmation', async () => {
    state.toggle();
    await fixture.whenStable();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el().querySelector('app-history-panel')).not.toBeNull();
    });

    Array.from(el().querySelectorAll('app-history-panel button'))
      .find((b) => b.textContent!.includes('Clear'))!
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await fixture.whenStable();

    expect(state.isOpen()).toBe(false);
    expect(el().querySelector('ox-confirm-sheet')).not.toBeNull();
    expect(calls.some((c) => c.cmd === 'clear_history')).toBe(false);

    Array.from(el().querySelectorAll('ox-confirm-sheet button'))
      .find((b) => b.textContent!.includes('Clear History'))!
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));

    await vi.waitFor(() => expect(calls.some((c) => c.cmd === 'clear_history')).toBe(true));
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el().querySelector('ox-confirm-sheet')).toBeNull();
    });
  });
});
