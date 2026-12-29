import { Directive, TemplateRef, inject } from '@angular/core';
import { TabContentContext } from '@tabs/models/tab-content-context';

/**
 * Marks the template the window shell renders once per open tab, inside that tab's panel:
 *
 * ```html
 * <app-window-shell>
 *   <ng-template shellTabContent let-tab>
 *     @switch (tab.kind) { @case ('query') { <app-query-tab [tab]="tab" /> } … }
 *   </ng-template>
 * </app-window-shell>
 * ```
 *
 * A tab's content renders the first time the tab is selected and stays alive while the tab is open, so an
 * editor keeps its text, cursor and results when the user switches tabs.
 */
@Directive({ selector: 'ng-template[shellTabContent]' })
export class WorkspaceTabContentDirective {
  readonly template = inject<TemplateRef<TabContentContext>>(TemplateRef);

  static ngTemplateContextGuard(
    _directive: WorkspaceTabContentDirective,
    context: unknown,
  ): context is TabContentContext {
    return true;
  }
}
