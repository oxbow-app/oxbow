import { Component, computed, input, output, resource, signal } from '@angular/core';
import { LucideCheck, LucideEye, LucideUndo2 } from '@lucide/angular';
import { PendingSql } from '@row-edits/models/pending-sql';
import { previewErrorText } from '@row-edits/preview-error-text';
import { SqlPreviewComponent } from '@row-edits/sql-preview/sql-preview.component';

let nextId = 0;

/**
 * The floating bar that counts pending changes (rows edited in the grid, or schema changes in the diagram) and offers
 * Preview SQL (every statement the action would run, in a popover), Discard and the action itself (Save).
 */
@Component({
  selector: 'app-pending-changes-bar',
  imports: [LucideCheck, LucideEye, LucideUndo2, SqlPreviewComponent],
  templateUrl: './pending-changes-bar.component.html',
  styleUrl: './pending-changes-bar.component.css',
  host: {
    role: 'group',
    'aria-label': 'Pending changes',
  },
})
export class PendingChangesBarComponent {
  /** How many changes are pending: rows in the grid, schema changes in the diagram and a definition. */
  readonly count = input.required<number>();
  /** What `count` counts: `rows` says "1 row changed", `changes` says "1 change". */
  readonly counting = input<'rows' | 'changes'>('changes');
  /** While the changes are being saved: both buttons are disabled and the action says so. */
  readonly saving = input(false);
  /** Where Preview SQL gets its SQL; `null` hides the button. */
  readonly sql = input<PendingSql | null>(null);
  /** The primary button, and what it says while the changes are being saved. */
  readonly actionLabel = input('Save');
  readonly busyLabel = input('Saving…');

  readonly discard = output<void>();
  readonly save = output<void>();

  private readonly id = `pending-preview-${nextId++}`;
  private readonly anchor = `--${this.id}`;
  private readonly previewOpen = signal(false);

  private readonly label = computed(() => {
    const count = this.count();
    const amount = count.toLocaleString('en-US');
    if (this.counting() === 'rows') {
      return `${amount} ${count === 1 ? 'row' : 'rows'} changed`;
    }
    return `${amount} ${count === 1 ? 'change' : 'changes'}`;
  });

  private readonly preview = resource({
    params: () => (this.previewOpen() ? (this.sql() ?? undefined) : undefined),
    loader: ({ params }) => params.load(),
  });
  private readonly engine = computed(() => this.sql()?.engine ?? 'postgres');
  private readonly script = computed(() => {
    if (!this.preview.hasValue()) {
      return null;
    }
    const script = this.preview.value();
    return script === '' ? null : script;
  });
  private readonly message = computed(() => {
    switch (this.preview.status()) {
      case 'error':
        return previewErrorText(this.preview.error());
      case 'resolved':
      case 'local':
        return 'No change to run.';
      default:
        return 'Loading…';
    }
  });

  private onToggle(event: ToggleEvent): void {
    this.previewOpen.set(event.newState === 'open');
  }
}
