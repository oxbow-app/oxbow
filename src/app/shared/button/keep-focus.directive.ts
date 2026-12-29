import { Directive } from '@angular/core';

/**
 * Keeps the focus where it is when the button is pressed: `<button oxButton oxKeepFocus>Cancel</button>`.
 * Without it, pressing Cancel first blurs the field being edited, which marks it as touched and flashes its
 * validation message while the form closes. The click still happens; only the focus change is skipped.
 */
@Directive({
  selector: '[oxKeepFocus]',
  host: { '(mousedown)': '$event.preventDefault()' },
})
export class KeepFocusDirective {}
