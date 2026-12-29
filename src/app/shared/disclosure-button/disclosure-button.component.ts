import { Component, input } from '@angular/core';
import { LucideChevronRight } from '@lucide/angular';

/**
 * A quiet button that folds and unfolds a part of a form, like an AppKit disclosure triangle:
 * `<button oxDisclosureButton [expanded]="open()" controls="tls-options" (click)="toggle()">Options</button>`.
 *
 * The chevron points right while folded and down while open. `controls` is the id of the folded part; it is
 * announced only while that part is in the page.
 */
@Component({
  selector: 'button[oxDisclosureButton]',
  imports: [LucideChevronRight],
  templateUrl: './disclosure-button.component.html',
  styleUrl: './disclosure-button.component.css',
  host: {
    type: 'button',
    '[attr.aria-expanded]': 'expanded()',
    '[attr.aria-controls]': 'expanded() ? controls() : null',
  },
})
export class DisclosureButtonComponent {
  readonly expanded = input.required<boolean>();
  /** The id of the element this button shows and hides. */
  readonly controls = input.required<string>();
}
