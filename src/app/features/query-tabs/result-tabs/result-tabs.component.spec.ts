import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { MESSAGES_TAB_ID } from '@query-tabs/messages-tab-id';
import { PlanResult } from '@query-plan/models/plan-result';
import { QuerySession } from '@query-tabs/query-session';
import { ResultTabsComponent } from './result-tabs.component';

type Status = 'running' | 'succeeded' | 'failed' | 'cancelled';

describe('ResultTabsComponent', () => {
  const closeResult = vi.fn();
  const closePlan = vi.fn();
  const closeMessages = vi.fn();
  const closeOtherResults = vi.fn();
  const closeAllResults = vi.fn();
  const popup = vi.fn<
    (items: readonly NativeMenuItem[], at?: { x: number; y: number }) => Promise<void>
  >(async () => undefined);

  beforeEach(() => {
    vi.clearAllMocks();
    TestBed.configureTestingModule({
      providers: [{ provide: NativeMenuIpcService, useValue: { popup } }],
    });
  });

  beforeAll(() => {
    Element.prototype.scrollIntoView ??= () => undefined;
  });

  afterEach(() => vi.restoreAllMocks());

  /** A session with one statement tab per status; the Messages tab is selected so no result panel renders. */
  async function render(
    statuses: Status[],
    plan: PlanResult | null = null,
    options: { messages?: number; running?: boolean } = {},
  ): Promise<HTMLElement> {
    const session = {
      pristine: signal(false),
      results: signal(
        statuses.map((status, i) => ({
          id: `r${i}`,
          label: `${i + 1}. SELECT`,
          run: { status: signal(status) },
        })),
      ),
      selectedId: signal(MESSAGES_TAB_ID),
      messages: signal(
        Array.from({ length: options.messages ?? 1 }, (_, id) => ({
          id,
          kind: 'cancelled',
          label: 'Run',
        })),
      ),
      plan: signal(plan),
      running: signal(options.running ?? false),
      closePlan,
      closeMessages,
      select: () => undefined,
      closeResult,
      closeOtherResults,
      closeAllResults,
    } as unknown as QuerySession;
    const fixture = TestBed.createComponent(ResultTabsComponent);
    fixture.componentRef.setInput('session', session);
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  const slotIcons = (element: HTMLElement) =>
    [...element.querySelectorAll('.tab .slot svg')].map((icon) => icon.getAttribute('class'));

  it('keeps one icon slot per tab: spinner, failure, cancellation or success', async () => {
    const element = await render(['running', 'failed', 'cancelled', 'succeeded']);

    const icons = slotIcons(element).slice(0, 4);
    expect(icons[0]).toContain('spinner');
    expect(icons[1]).toContain('danger');
    expect(icons[2]).toContain('cancelled');
    expect(icons[2]).not.toContain('danger');
    expect(icons[3]).toContain('success');
  });

  it('offers to close a finished statement and Messages, but not a running statement', async () => {
    const element = await render(['running', 'succeeded', 'failed']);

    const tabs = [...element.querySelectorAll('.tab')];
    expect(tabs.map((tab) => tab.querySelector('.close') !== null)).toEqual([
      false,
      true,
      true,
      true,
    ]);
  });

  describe('Messages tab', () => {
    const messagesTab = (element: HTMLElement) =>
      element.querySelector<HTMLElement>('.tab.messages');

    it('closes from its button', async () => {
      const element = await render(['succeeded']);

      messagesTab(element)?.querySelector<HTMLElement>('button.close')?.click();

      expect(closeMessages).toHaveBeenCalledOnce();
    });

    it('cannot close while a statement runs, and is gone with no messages', async () => {
      const running = await render(['running'], null, { running: true });
      expect(messagesTab(running)?.querySelector('button.close')).toBeNull();

      const closed = await render(['succeeded'], null, { messages: 0 });
      expect(messagesTab(closed)).toBeNull();
    });
  });

  it('closes a statement from its button', async () => {
    const element = await render(['succeeded']);

    element.querySelector<HTMLElement>('button.close')?.click();

    expect(closeResult).toHaveBeenCalledWith('r0');
  });

  describe('Plan tab', () => {
    const plan = (status: PlanResult['status']): PlanResult => ({
      request: { sql: 'select 1', span: { start: 0, end: 8 } },
      analyze: false,
      status,
      plan: null,
      error: null,
    });
    const planTab = (element: HTMLElement) => element.querySelector<HTMLElement>('.tab.plan');

    it('is absent until a plan is asked for', async () => {
      const element = await render(['succeeded']);

      expect(planTab(element)).toBeNull();
    });

    it('sits between the statements and Messages, and closes from its button', async () => {
      const element = await render(['succeeded'], plan('cancelled'));

      const labels = [...element.querySelectorAll('.tab')].map((tab) => tab.textContent?.trim());
      expect(labels).toEqual(['1. SELECT', 'Plan', 'Messages']);
      planTab(element)?.querySelector<HTMLElement>('button.close')?.click();
      expect(closePlan).toHaveBeenCalledOnce();
    });

    it('cannot close while its plan is being read', async () => {
      const element = await render([], plan('running'));

      expect(planTab(element)?.querySelector('button.close')).toBeNull();
    });
  });

  describe('context menu', () => {
    const items = () =>
      popup.mock.lastCall![0] as readonly { text: string; enabled: boolean; choose: () => void }[];

    it('opens on right-click and closes what each item says', async () => {
      const element = await render(['succeeded', 'succeeded']);

      element
        .querySelector('.tab')!
        .dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));

      expect(items().map((item) => item.text)).toEqual([
        'Close Result',
        'Close Other Results',
        'Close All Results',
      ]);
      items()[0].choose();
      items()[1].choose();
      items()[2].choose();
      expect(closeResult).toHaveBeenCalledWith('r0');
      expect(closeOtherResults).toHaveBeenCalledWith('r0');
      expect(closeAllResults).toHaveBeenCalled();
    });

    it('opens from the keyboard', async () => {
      const element = await render(['succeeded']);

      element
        .querySelector('.tab')!
        .dispatchEvent(new KeyboardEvent('keydown', { key: 'F10', shiftKey: true, bubbles: true }));

      expect(popup).toHaveBeenCalled();
    });

    it('disables what a running result cannot close', async () => {
      const element = await render(['running']);

      element
        .querySelector('.tab')!
        .dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));

      expect(items().map((item) => item.enabled)).toEqual([false, false, false]);
    });
  });

  describe('list of results', () => {
    it('stays away while the tabs fit', async () => {
      const element = await render(['succeeded']);

      expect(element.querySelector('app-result-list-menu')).toBeNull();
    });

    it('appears when the tabs do not fit', async () => {
      vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockReturnValue(500);
      vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(100);

      const element = await render(['succeeded', 'failed']);

      expect(element.querySelector('app-result-list-menu')).not.toBeNull();
    });
  });
});
