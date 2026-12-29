import { Component } from '@angular/core';

/** Windows' minimize glyph: one thin line, drawn at the window buttons' 10px. */
@Component({
  selector: 'svg[oxWindowMinimizeIcon]',
  template: `<svg:path d="M0 5.5h10" />`,
  host: {
    viewBox: '0 0 10 10',
    fill: 'none',
    stroke: 'currentColor',
    'stroke-width': '1',
    'aria-hidden': 'true',
  },
})
export class WindowMinimizeIconComponent {}
