import {
  afterNextRender,
  booleanAttribute,
  Component,
  computed,
  effect,
  ElementRef,
  inject,
  Injector,
  input,
  model,
  signal,
  viewChild,
} from '@angular/core';
import { LucideChevronDown } from '@lucide/angular';
import { TextFieldComponent } from '@shared/text-field/text-field.component';
import { ChipOption } from './models/chip-option';

/** The value of the Custom… item; no SQL type or column name holds a NUL. */
const CUSTOM = '\u0000custom';

/**
 * A small popup in a column header of the Import Data sheet: a column's type in a new table (`tone="type"`,
 * in the type color) or the table column a file column goes into. The menu is the system one. With `custom`
 * it ends in Custom…, which turns the chip into a field to type any value (`varchar(80)`); Enter or leaving
 * the field keeps what was typed, Esc puts the chip back as it was. The chip is as wide as what it says: a
 * native select is as wide as its longest option, so it lies invisible over the chip and takes the clicks,
 * the keys and the focus.
 */
@Component({
  selector: 'app-column-chip',
  imports: [LucideChevronDown, TextFieldComponent],
  templateUrl: './column-chip.component.html',
  styleUrl: './column-chip.component.css',
  host: {
    '[class.type]': "tone() === 'type'",
    '[class.editing]': 'editing()',
  },
})
export class ColumnChipComponent {
  private readonly injector = inject(Injector);

  readonly value = model.required<string>();
  readonly options = input.required<readonly ChipOption[]>();
  /** Accessible name of the popup and the field. */
  readonly label = input.required<string>();
  readonly disabled = input(false);
  readonly custom = input(false, { transform: booleanAttribute });
  readonly tone = input<'type' | 'plain'>('plain');

  private readonly customValue = CUSTOM;
  private readonly editing = signal(false);
  private readonly field = viewChild<ElementRef<HTMLInputElement>>('field');
  private readonly popup = viewChild<ElementRef<HTMLSelectElement>>('popup');

  /** The options, with the value first when it is none of them (a type typed in). */
  private readonly shown = computed(() => {
    const value = this.value();
    const options = this.options();
    return value === '' || options.some((option) => option.value === value)
      ? options
      : [{ value, label: value }, ...options];
  });

  /** What the chip says: the picked option's label. */
  private readonly shownLabel = computed(() => {
    const value = this.value();
    return this.shown().find((option) => option.value === value)?.label ?? value;
  });

  constructor() {
    // The field replaces the popup: it takes the focus with its text selected, ready to type over.
    effect(() => {
      const field = this.field()?.nativeElement;
      field?.focus();
      field?.select();
    });
  }

  private pick(event: Event): void {
    const popup = event.target as HTMLSelectElement;
    if (popup.value !== CUSTOM) {
      this.value.set(popup.value);
      return;
    }
    popup.value = this.value();
    this.editing.set(true);
  }

  private commit(event: Event): void {
    if (!this.editing()) {
      return;
    }
    const typed = (event.target as HTMLInputElement).value.trim();
    if (typed !== '') {
      this.value.set(typed);
    }
    this.close();
  }

  /** Esc leaves the field without closing the sheet. */
  private cancel(event: Event): void {
    event.preventDefault();
    event.stopPropagation();
    this.close();
  }

  private close(): void {
    const hadFocus = this.field()?.nativeElement === document.activeElement;
    this.editing.set(false);
    if (hadFocus) {
      afterNextRender(() => this.popup()?.nativeElement.focus(), { injector: this.injector });
    }
  }
}
