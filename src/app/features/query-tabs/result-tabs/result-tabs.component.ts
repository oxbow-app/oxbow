import {
  afterRenderEffect,
  Component,
  computed,
  ElementRef,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { Tab, TabContent, TabList, TabPanel, Tabs } from '@angular/aria/tabs';
import { LucideCircleX, LucideListTree, LucideMessageSquare, LucideX } from '@lucide/angular';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { PlanViewComponent } from '@query-plan/plan-view/plan-view.component';
import { MESSAGES_TAB_ID } from '@query-tabs/messages-tab-id';
import { PLAN_TAB_ID } from '@query-tabs/plan-tab-id';
import { StatementResult } from '@query-tabs/models/statement-result';
import { QuerySession } from '@query-tabs/query-session';
import { ResultListMenuComponent } from '@query-tabs/result-tabs/result-list-menu/result-list-menu.component';
import { ResultStatusIconComponent } from '@query-tabs/result-tabs/result-status-icon/result-status-icon.component';
import { RunMessagesComponent } from '@query-tabs/run-messages/run-messages.component';
import { StatementResultViewComponent } from '@query-tabs/statement-result/statement-result.component';
import { isMenuKey, menuAnchor } from '@shared/context-menu/menu-key';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { ShortcutKeysComponent } from '@shared/platform/shortcut-keys.component';

/**
 * The lower half of a query tab: one tab per statement of the last run ("1. SELECT", "2. UPDATE"), the Plan
 * tab once a plan was asked for, and the Messages tab, on Angular Aria tabs. Tabs that do not fit scroll sideways and are also listed in a menu. Middle
 * click closes a result; right-click or ⇧F10 opens its native menu. Before the first run it shows how to run something.
 */
@Component({
  selector: 'app-result-tabs',
  imports: [
    Tabs,
    TabList,
    Tab,
    TabPanel,
    TabContent,
    StatementResultViewComponent,
    PlanViewComponent,
    RunMessagesComponent,
    IconButtonComponent,
    LucideCircleX,
    LucideListTree,
    LucideMessageSquare,
    LucideX,
    ResultListMenuComponent,
    ResultStatusIconComponent,
    ShortcutKeysComponent,
  ],
  templateUrl: './result-tabs.component.html',
  styleUrl: './result-tabs.component.css',
})
export class ResultTabsComponent {
  readonly session = input.required<QuerySession>();

  private readonly messagesId = MESSAGES_TAB_ID;
  private readonly planId = PLAN_TAB_ID;
  private readonly failed = computed(() =>
    this.session()
      .messages()
      .some((message) => message.kind === 'failed'),
  );

  private readonly overflowing = signal(false);

  private readonly menus = inject(NativeMenuIpcService);
  private readonly scroller = viewChild<ElementRef<HTMLElement>>('scroller');

  constructor() {
    // A new statement or a click on a tab half cut off by the edge brings that tab into view.
    afterRenderEffect(() => {
      this.session().selectedId();
      this.revealSelected();
    });

    // The window resizing changes what fits, and so does a run or a closed tab.
    afterRenderEffect((onCleanup) => {
      const scroller = this.scroller()?.nativeElement;
      // Always there in the webview; jsdom (the specs) has none.
      if (scroller === undefined || typeof ResizeObserver === 'undefined') {
        return;
      }
      const resizes = new ResizeObserver(() => this.measureOverflow());
      resizes.observe(scroller);
      onCleanup(() => resizes.disconnect());
    });
    afterRenderEffect(() => {
      this.session().results();
      this.measureOverflow();
    });
  }

  private select(id: string | undefined): void {
    if (id !== undefined) {
      this.session().select(id);
    }
  }

  /** From the list of results: the chosen tab may be the selected one, scrolled out of view since. */
  private choose(id: string): void {
    this.session().select(id);
    this.revealSelected();
  }

  private close(event: Event, id: string): void {
    event.stopPropagation();
    this.session().closeResult(id);
  }

  private closeOnMiddleClick(event: MouseEvent, id: string): void {
    if (event.button !== 1) {
      return;
    }
    event.preventDefault();
    this.session().closeResult(id);
  }

  private closePlan(event: Event): void {
    event.stopPropagation();
    this.session().closePlan();
  }

  private closeMessages(event: Event): void {
    event.stopPropagation();
    this.session().closeMessages();
  }

  private closeMessagesOnMiddleClick(event: MouseEvent): void {
    if (event.button !== 1) {
      return;
    }
    event.preventDefault();
    this.session().closeMessages();
  }

  private closePlanOnMiddleClick(event: MouseEvent): void {
    if (event.button !== 1) {
      return;
    }
    event.preventDefault();
    this.session().closePlan();
  }

  private onContextMenu(event: MouseEvent, result: StatementResult): void {
    event.preventDefault();
    this.openMenu(result, { x: event.clientX, y: event.clientY });
  }

  private onTabKeydown(event: KeyboardEvent, result: StatementResult): void {
    if (!isMenuKey(event)) {
      return;
    }
    event.preventDefault();
    this.openMenu(result, menuAnchor(event.currentTarget as HTMLElement));
  }

  /** A mouse wheel only scrolls vertically; on the strip that means sideways. */
  private scrollSideways(event: WheelEvent): void {
    if (event.deltaX === 0) {
      (event.currentTarget as HTMLElement).scrollLeft += event.deltaY;
    }
  }

  /** Running results cannot close, so each item is enabled only when it has something to close. */
  private openMenu(result: StatementResult, at: { x: number; y: number }): void {
    const session = this.session();
    const closable = session.results().filter((other) => other.run.status() !== 'running');
    void this.menus.popup(
      [
        {
          kind: 'item',
          text: 'Close Result',
          enabled: closable.includes(result),
          choose: () => session.closeResult(result.id),
        },
        {
          kind: 'item',
          text: 'Close Other Results',
          enabled: closable.some((other) => other !== result),
          choose: () => session.closeOtherResults(result.id),
        },
        {
          kind: 'item',
          text: 'Close All Results',
          enabled: closable.length > 0,
          choose: () => session.closeAllResults(),
        },
      ],
      at,
    );
  }

  private revealSelected(): void {
    this.scroller()
      ?.nativeElement.querySelector('.tab.active')
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  private measureOverflow(): void {
    const scroller = this.scroller()?.nativeElement;
    this.overflowing.set(scroller !== undefined && scroller.scrollWidth > scroller.clientWidth);
  }
}
