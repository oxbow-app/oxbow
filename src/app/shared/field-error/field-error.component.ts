import { Component, computed, input } from '@angular/core';
import { FieldTree } from '@angular/forms/signals';

/**
 * The first validation message of a Signal Forms field, once the user touched it or tried to submit:
 * `<ox-field-error [field]="form.host" />`. Renders nothing while the field is valid or untouched.
 */
@Component({
  selector: 'ox-field-error',
  templateUrl: './field-error.component.html',
  styleUrl: './field-error.component.css',
})
export class FieldErrorComponent<T> {
  readonly field = input.required<FieldTree<T>>();

  private readonly message = computed(() => {
    const state = this.field()();
    if (!state.touched()) {
      return null;
    }
    return state.errors()[0]?.message ?? null;
  });
}
