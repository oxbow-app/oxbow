import { Component, ElementRef, effect, input, output, viewChild } from '@angular/core';
import { showModal } from '@shared/sheet/show-modal';

/**
 * A modal `<dialog>` in the middle of the window, shown without animation: the one dialog style of the app.
 * Show it with `@if` (it opens when it renders) and remove it on `dismissed`, which fires on `Esc`.
 *
 * ```html
 * @if (editing()) {
 *   <ox-sheet heading="New Connection" (dismissed)="editing.set(false)">…form and actions…</ox-sheet>
 * }
 * ```
 *
 * Put the buttons in an element with the `sheetActions` attribute, anywhere in the content (inside a `<form>`
 * too): it is laid out right-aligned, and a button in it with the `leading` class sits on the left.
 *
 * Its width is `--size-sheet`; a host can set the property to another size (a short question, a script).
 */
@Component({
  selector: 'ox-sheet',
  templateUrl: './sheet.component.html',
  styleUrl: './sheet.component.css',
})
export class SheetComponent {
  readonly heading = input.required<string>();
  /** Fires when the user presses `Esc`; the parent removes the sheet. */
  readonly dismissed = output<void>();

  private readonly headingId = `ox-sheet-heading-${crypto.randomUUID()}`;
  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>('dialog');

  constructor() {
    // Opening a <dialog> modally is a DOM side effect Angular has no binding for.
    effect(() => showModal(this.dialog().nativeElement));
  }

  private cancel(event: Event): void {
    event.preventDefault();
    this.dismissed.emit();
  }
}
