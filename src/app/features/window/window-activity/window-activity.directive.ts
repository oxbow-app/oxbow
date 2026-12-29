import { DOCUMENT, Directive, inject } from '@angular/core';

/**
 * Sets `data-window-inactive` on `<html>` while the window is not key, so lists and grids can turn their
 * selection gray (`--color-selection-unfocused`) and toolbars dim, as on macOS. Applied once, on the root.
 */
@Directive({
  selector: '[appWindowActivity]',
  host: {
    '(window:focus)': 'setActive(true)',
    '(window:blur)': 'setActive(false)',
  },
})
export class WindowActivityDirective {
  private readonly document = inject(DOCUMENT);

  constructor() {
    this.setActive(this.document.hasFocus());
  }

  private setActive(active: boolean): void {
    this.document.documentElement.toggleAttribute('data-window-inactive', !active);
  }
}
