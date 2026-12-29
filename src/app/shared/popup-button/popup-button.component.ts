import { booleanAttribute, Component, input } from '@angular/core';

/**
 * A macOS popup button on a native `<select>`, so the menu itself is the system one:
 * `<select oxPopupButton [formField]="form.tls"><option value="prefer">Prefer</option></select>`.
 *
 * With `flat` it is the inline variant for status bars: no box at rest, the surrounding text size and colour,
 * hover and pressed backgrounds, and no system arrow (`appearance: none`; the menu stays native). Wrap it with
 * a relatively positioned wrapper that draws the chevrons icon over the reserved right padding.
 */
@Component({
  selector: 'select[oxPopupButton]',
  templateUrl: './popup-button.component.html',
  host: { '[class.flat]': 'flat()' },
  styleUrl: './popup-button.component.css',
})
export class PopupButtonComponent {
  readonly flat = input(false, { transform: booleanAttribute });
}
