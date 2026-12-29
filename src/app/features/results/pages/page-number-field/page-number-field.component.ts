import { Component, computed, input, linkedSignal, output } from '@angular/core';
import { FormField, disabled, form, submit, validate } from '@angular/forms/signals';
import { pageNumberError } from '@results/pages/page-number-field/page-number-error';

const NUMBER = new Intl.NumberFormat('en-US');

type PageDraft = { page: number | null };

let nextId = 0;

/**
 * "Page [3] of 120" (or "Page [3]" while the page count is unknown): the current page as a field the user can
 * type another page into and go there with Return. Esc or leaving the field puts the current page back.
 */
@Component({
  selector: 'app-page-number-field',
  imports: [FormField],
  templateUrl: './page-number-field.component.html',
  styleUrl: './page-number-field.component.css',
})
export class PageNumberFieldComponent {
  /** The page shown, 0-based. */
  readonly pageIndex = input.required<number>();
  /** How many pages there are, once known. */
  readonly pageCount = input<number | null>(null);
  readonly disabled = input(false);
  /** Why the field is disabled, as its tooltip. */
  readonly hint = input<string | null>(null);
  /** The page to go to, 0-based. */
  readonly go = output<number>();

  private readonly id = `page-number-${nextId++}`;
  private readonly draft = linkedSignal<PageDraft>(() => ({ page: this.pageIndex() + 1 }));
  private readonly form = form(this.draft, (path) => {
    disabled(path.page, () => this.disabled());
    validate(path.page, ({ value }) => {
      const message = pageNumberError(value(), this.pageCount());
      return message === null ? undefined : { kind: 'pageNumber', message };
    });
  });
  private readonly error = computed(() => {
    const field = this.form.page();
    return field.touched() ? (field.errors()[0]?.message ?? null) : null;
  });
  private readonly countLabel = computed(() => {
    const count = this.pageCount();
    return count === null ? null : `of ${NUMBER.format(count)}`;
  });

  private async goToTyped(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      const page = this.draft().page;
      if (page !== null) {
        this.go.emit(page - 1);
      }
      return undefined;
    });
  }

  private restore(): void {
    this.form().reset({ page: this.pageIndex() + 1 });
  }
}
