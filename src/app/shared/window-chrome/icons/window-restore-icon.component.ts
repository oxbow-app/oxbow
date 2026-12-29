import { Component } from '@angular/core';

/** Windows' restore glyph, shown while the window is maximized: two overlapping squares. */
@Component({
  selector: 'svg[oxWindowRestoreIcon]',
  template: `<svg:rect x="0.5" y="2.5" width="7" height="7" />
    <svg:path d="M2.5 2.5v-2h7v7h-2" />`,
  host: {
    viewBox: '0 0 10 10',
    fill: 'none',
    stroke: 'currentColor',
    'stroke-width': '1',
    'aria-hidden': 'true',
  },
})
export class WindowRestoreIconComponent {}
