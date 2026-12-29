import { Component } from '@angular/core';

/** Windows' close glyph: a thin cross. */
@Component({
  selector: 'svg[oxWindowCloseIcon]',
  template: `<svg:path d="M0.5 0.5l9 9M9.5 0.5l-9 9" />`,
  host: {
    viewBox: '0 0 10 10',
    fill: 'none',
    stroke: 'currentColor',
    'stroke-width': '1',
    'aria-hidden': 'true',
  },
})
export class WindowCloseIconComponent {}
