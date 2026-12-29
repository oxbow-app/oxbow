import { Component } from '@angular/core';

/** Windows' maximize glyph: a thin square. */
@Component({
  selector: 'svg[oxWindowMaximizeIcon]',
  template: `<svg:rect x="0.5" y="0.5" width="9" height="9" />`,
  host: {
    viewBox: '0 0 10 10',
    fill: 'none',
    stroke: 'currentColor',
    'stroke-width': '1',
    'aria-hidden': 'true',
  },
})
export class WindowMaximizeIconComponent {}
