import { Component, ElementRef, afterNextRender, input, output, viewChild } from '@angular/core';

/**
 * An inline field that renames something in place (a saved query's sidebar row, a query tab). It takes focus
 * with its text selected;
 * Enter or leaving the field commits, Esc cancels. Keys stay inside it, so the surrounding tree does not
 * see arrows, Space or type-ahead.
 */
@Component({
  selector: 'app-inline-name-field',
  templateUrl: './inline-name-field.component.html',
  styleUrl: './inline-name-field.component.css',
})
export class InlineNameFieldComponent {
  /** The current name, shown selected. */
  readonly value = input.required<string>();
  /** What the field names, for screen readers ("Query name"). */
  readonly label = input.required<string>();
  readonly committed = output<string>();
  readonly cancelled = output<void>();

  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>('field');
  private done = false;

  constructor() {
    afterNextRender(() => {
      const input = this.field().nativeElement;
      input.focus();
      input.select();
    });
  }

  private onKeydown(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.key === 'Enter') {
      event.preventDefault();
      this.commit();
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      this.finish(() => this.cancelled.emit());
    }
  }

  private commit(): void {
    this.finish(() => this.committed.emit(this.field().nativeElement.value));
  }

  /** Enter and the blur that follows it must not commit twice. */
  private finish(emit: () => void): void {
    if (this.done) {
      return;
    }
    this.done = true;
    emit();
  }
}
