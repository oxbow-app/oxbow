import { Component, input } from '@angular/core';

/**
 * AppKit text field styling for a native `<input>`: `<input oxTextField [formField]="form.host" mono />`.
 * It works with Signal Forms' `[formField]` and with plain bindings. `mono` sets SF Mono, for hosts, ports,
 * users and paths. A touched invalid field (Signal Forms sets `aria-invalid`) gets a danger border.
 */
@Component({
  selector: 'input[oxTextField]',
  template: '',
  styleUrl: './text-field.component.css',
  host: {
    '[class.mono]': 'mono()',
    autocomplete: 'off',
    autocapitalize: 'off',
    spellcheck: 'false',
  },
})
export class TextFieldComponent {
  readonly mono = input(false, { transform: (value: boolean | '') => value !== false });
}
