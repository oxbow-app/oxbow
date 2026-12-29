import { Directive, ElementRef, inject, input, model } from '@angular/core';

/** How far one arrow key press moves the handle, in pixels. */
const KEY_STEP = 16;

/**
 * A vertical resize handle on the trailing edge of a pane: `<div oxWidthHandle [(width)]="sidebarWidth"></div>`,
 * placed inside the pane, which sizes itself from `width`; `edge="start"` puts it on the leading edge of a pane
 * docked on the right, which grows as the handle moves left. Dragging with the pointer (captured, so it keeps
 * tracking outside the handle) or the left and right arrows set `width` in pixels, kept between `min` and `max`.
 * Double-click restores `initial`.
 *
 * While dragging, the width goes straight to the `liveProperty` CSS custom property of `liveTarget`, once per
 * animation frame, and `width` is only set when the drag ends: a signal write per pointer move would re-render the
 * whole window on every move and the drag would stutter.
 */
@Directive({
  selector: '[oxWidthHandle]',
  host: {
    role: 'separator',
    tabindex: '0',
    'aria-orientation': 'vertical',
    '[attr.aria-label]': 'label()',
    '[attr.aria-valuemin]': 'min()',
    '[attr.aria-valuemax]': 'max()',
    '[attr.aria-valuenow]': 'width()',
    '(pointerdown)': 'start($event)',
    '(pointermove)': 'move($event)',
    '(pointerup)': 'end($event)',
    '(pointercancel)': 'end($event)',
    '(dblclick)': 'width.set(initial())',
    '(keydown.arrowleft)': 'nudge($event, -1)',
    '(keydown.arrowright)': 'nudge($event, 1)',
  },
})
export class WidthHandleDirective {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  /** The pane's width in pixels. Two-way. */
  readonly width = model(280);
  readonly min = input(220);
  readonly max = input(480);
  /** What double-click goes back to. */
  readonly initial = input(280);
  readonly label = input('Resize Sidebar');
  /** The element whose CSS custom property sizes the pane; without it a drag sets `width` on every move. */
  readonly liveTarget = input<HTMLElement | null>(null);
  readonly liveProperty = input('--sidebar-width');
  /** The pane's edge the handle sits on: `end` (the right one) or `start` (the left one). */
  readonly edge = input<'start' | 'end'>('end');

  private dragging = false;
  private pendingWidth: number | null = null;
  private frame: number | null = null;

  private start(event: PointerEvent): void {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    this.dragging = true;
    this.host.nativeElement.setPointerCapture(event.pointerId);
  }

  private move(event: PointerEvent): void {
    const pane = this.host.nativeElement.parentElement;
    if (!this.dragging || pane === null) {
      return;
    }
    const bounds = pane.getBoundingClientRect();
    const width = this.clamp(
      this.edge() === 'start' ? bounds.right - event.clientX : event.clientX - bounds.left,
    );
    const target = this.liveTarget();
    if (target === null) {
      this.width.set(width);
      return;
    }
    this.pendingWidth = width;
    this.frame ??= requestAnimationFrame(() => this.paint(target));
  }

  private end(event: PointerEvent): void {
    if (!this.dragging) {
      return;
    }
    this.dragging = false;
    this.host.nativeElement.releasePointerCapture(event.pointerId);
    if (this.frame !== null) {
      cancelAnimationFrame(this.frame);
      this.frame = null;
    }
    if (this.pendingWidth !== null) {
      // Painted here too: when the drag ends on the width it started at, `width` does not change, its binding
      // is not written again, and the pane would keep the last width painted on the way.
      this.liveTarget()?.style.setProperty(this.liveProperty(), `${this.pendingWidth}px`);
      this.width.set(this.pendingWidth);
      this.pendingWidth = null;
    }
  }

  private paint(target: HTMLElement): void {
    this.frame = null;
    if (this.pendingWidth !== null) {
      target.style.setProperty(this.liveProperty(), `${this.pendingWidth}px`);
    }
  }

  private nudge(event: Event, direction: number): void {
    event.preventDefault();
    const outward = this.edge() === 'start' ? -direction : direction;
    this.width.set(this.clamp(this.width() + outward * KEY_STEP));
  }

  private clamp(value: number): number {
    return Math.round(Math.min(this.max(), Math.max(this.min(), value)));
  }
}
