import { Directive, input, output } from '@angular/core';
import { MIN_COLUMN_WIDTH } from '@results/grid/columns/min-column-width';

/**
 * Drag handle on a header's trailing edge. Captures the pointer while dragging and emits the new width of the
 * column, never below the minimum. Clicks on it never reach the header (which would select the column).
 */
@Directive({
  selector: '[appColumnResize]',
  host: {
    role: 'separator',
    'aria-orientation': 'vertical',
    'aria-label': 'Resize column',
    '(pointerdown)': 'start($event)',
    '(pointermove)': 'move($event)',
    '(pointerup)': 'end($event)',
    '(lostpointercapture)': 'end($event)',
    '(mousedown)': '$event.stopPropagation()',
    '(click)': '$event.stopPropagation()',
  },
})
export class ColumnResizeHandleDirective {
  /** The column's current width. */
  readonly width = input.required<number>({ alias: 'appColumnResize' });
  readonly resized = output<number>();

  private origin: { x: number; width: number } | undefined;

  private start(event: PointerEvent): void {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    (event.target as Element).setPointerCapture?.(event.pointerId);
    this.origin = { x: event.clientX, width: this.width() };
  }

  private move(event: PointerEvent): void {
    if (this.origin === undefined) {
      return;
    }
    const width = Math.max(
      MIN_COLUMN_WIDTH,
      Math.round(this.origin.width + event.clientX - this.origin.x),
    );
    this.resized.emit(width);
  }

  private end(event: PointerEvent): void {
    if (this.origin === undefined) {
      return;
    }
    (event.target as Element).releasePointerCapture?.(event.pointerId);
    this.origin = undefined;
  }
}
