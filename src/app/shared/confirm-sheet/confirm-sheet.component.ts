import { Component, input, output } from '@angular/core';
import { ButtonComponent } from '@shared/button/button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';

/**
 * An alert in the middle of the window, without animation, that asks before a destructive action (never
 * `window.confirm`). Show it with `@if` and remove it on
 * either output:
 *
 * ```html
 * <ox-confirm-sheet heading="Delete “Local”?" message="…" confirmLabel="Delete"
 *   (confirmed)="delete()" (cancelled)="asking.set(false)" />
 * ```
 *
 * The confirm button is destructive-styled and `Esc` cancels. `busy` disables both buttons while the action runs,
 * and `error` shows a line above them when it failed.
 */
@Component({
  selector: 'ox-confirm-sheet',
  imports: [ButtonComponent, SheetComponent],
  templateUrl: './confirm-sheet.component.html',
  styleUrl: './confirm-sheet.component.css',
})
export class ConfirmSheetComponent {
  readonly heading = input.required<string>();
  readonly message = input.required<string>();
  readonly confirmLabel = input.required<string>();
  /** `primary` for a confirmation that grants something (Allow Writes) rather than deletes it. */
  readonly tone = input<'destructive' | 'primary'>('destructive');
  readonly busy = input(false);
  readonly error = input<string | null>(null);
  readonly confirmed = output<void>();
  readonly cancelled = output<void>();
}
