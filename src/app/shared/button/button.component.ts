import { Component, input } from '@angular/core';
import { ButtonVariant } from '@shared/button/button-variant';

/**
 * An AppKit push button on a native `<button>`: `<button oxButton>Cancel</button>`.
 *
 * - `variant="primary"`: accent fill. At most one per toolbar or sheet.
 * - `variant="destructive"`: push button with danger text, for confirmations that delete.
 * - `aria-pressed`: a toggle; when it is true the button shows the accent tint.
 *
 * Content is projected, so an icon or a `<kbd>` shortcut hint can sit next to the label.
 */
@Component({
  selector: 'button[oxButton]',
  templateUrl: './button.component.html',
  styleUrl: './button.component.css',
  host: {
    '[attr.data-variant]': 'variant()',
    '[attr.type]': 'type()',
  },
})
export class ButtonComponent {
  readonly variant = input<ButtonVariant>('default');
  /** Defaults to `button` so a button inside a form never submits it by accident. */
  readonly type = input<'button' | 'submit'>('button');
}
