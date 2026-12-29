import { Component, DestroyRef, computed, inject, input, output, signal } from '@angular/core';
import {
  LucideCheck,
  LucideCircleSlash,
  LucideCopy,
  LucideLightbulb,
  LucideLoaderCircle,
} from '@lucide/angular';
import { isReadOnlyStatement } from '@export/is-read-only-statement';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { PlanResult } from '@query-plan/models/plan-result';
import { PlanTreeComponent } from '@query-plan/plan-tree/plan-tree.component';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { planSummary } from './plan-summary';
import { suggestionText } from './suggestion-text';

/** How long Copy shows that it copied. */
const COPIED_MS = 1500;

type PlanLayout = 'tree' | 'text';

/**
 * The Plan tab of a query tab: the plan as a tree, or as the text the server printed, with Copy; Explain
 * Analyze for a statement that only reads; and the indexes that are safe to suggest, each opened in a new
 * query tab and never run from here.
 */
@Component({
  selector: 'app-plan-view',
  imports: [
    PlanTreeComponent,
    ButtonComponent,
    IconButtonComponent,
    ErrorMessageComponent,
    SegmentedControlComponent,
    LucideCheck,
    LucideCircleSlash,
    LucideCopy,
    LucideLightbulb,
    LucideLoaderCircle,
  ],
  templateUrl: './plan-view.component.html',
  styleUrl: './plan-view.component.css',
})
export class PlanViewComponent {
  private readonly savedQueries = inject(SavedQueriesService);

  readonly result = input.required<PlanResult>();
  /** Something runs on the tab's session, so Explain Analyze has to wait. */
  readonly busy = input(false);
  /** Explain Analyze: run the statement and show its plan with real rows and times. */
  readonly analyze = output<void>();

  private readonly layouts: readonly Segment<PlanLayout>[] = [
    { value: 'tree', label: 'Tree' },
    { value: 'text', label: 'Text' },
  ];
  private readonly layout = signal<PlanLayout>('tree');
  private readonly plan = computed(() => this.result().plan);
  /** A plan that could not be read as a tree only has its text. */
  private readonly showsTree = computed(
    () => this.layout() === 'tree' && this.plan()?.root != null,
  );
  private readonly summary = computed(() => {
    const plan = this.plan();
    return plan === null ? null : planSummary(plan);
  });
  /**
   * Explain Analyze runs the statement, so it is offered only when the backend found it to be a read and the
   * statement starts with a reading keyword; the backend refuses anything else again when asked.
   */
  private readonly canAnalyze = computed(() => {
    const result = this.result();
    return result.plan?.analyze === 'available' && isReadOnlyStatement(result.request.sql);
  });
  /** Why the plan shows less than it could, in one line; null when nothing is missing. */
  private readonly note = computed(() => {
    const plan = this.plan();
    if (plan === null) {
      return null;
    }
    if (plan.root === null) {
      return 'Oxbow couldn’t read this plan as a tree, so here it is as the server printed it.';
    }
    if (plan.analyze === 'unsupported') {
      return 'This database only reports the steps of a plan: no rows, costs or run times.';
    }
    if (plan.analyze === 'notARead') {
      return 'Explain Analyze runs the statement, so it is only offered for statements that read.';
    }
    return null;
  });
  private readonly suggestions = computed(() =>
    (this.plan()?.suggestions ?? []).map((suggestion) => ({
      statement: suggestion.statement,
      text: suggestionText(suggestion),
    })),
  );

  /** Set for a moment after Copy copied, so the button shows it. */
  private readonly copied = signal(false);
  private copiedTimer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    inject(DestroyRef).onDestroy(() => clearTimeout(this.copiedTimer));
  }

  private async copy(): Promise<void> {
    const plan = this.plan();
    if (plan === null) {
      return;
    }
    try {
      await navigator.clipboard.writeText(plan.raw);
    } catch {
      return;
    }
    this.copied.set(true);
    clearTimeout(this.copiedTimer);
    this.copiedTimer = setTimeout(() => this.copied.set(false), COPIED_MS);
  }

  /** Opens the statement in a new query tab, for the user to read and run. */
  private openInEditor(statement: string): void {
    void this.savedQueries.create({ sql: `${statement};` });
  }
}
