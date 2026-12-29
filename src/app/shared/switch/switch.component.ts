import { Component } from '@angular/core';

/**
 * An AppKit switch for an on/off setting, drawn on a native checkbox so keyboard, focus and Signal Forms'
 * `[formField]` work as for any checkbox: `<input type="checkbox" oxSwitch [formField]="form.ssh" />`.
 */
@Component({
  selector: 'input[type=checkbox][oxSwitch]',
  template: '',
  styleUrl: './switch.component.css',
  host: { role: 'switch' },
})
export class SwitchComponent {}
