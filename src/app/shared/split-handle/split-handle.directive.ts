import { Directive, ElementRef, computed, inject, input, model } from '@angular/core';

/** How far one arrow key press moves the splitter, as a fraction of the container. */
const KEY_STEP = 0.05;

/**
 * A horizontal splitter between two stacked panes: `<div oxSplitHandle [(fraction)]="top"></div>`, placed
 * between them in a grid whose row sizes use `fraction`. Dragging with the pointer (captured, so it keeps
 * tracking outside the handle) or the up and down arrows set `fraction`: the share of the parent's height
 * given to the top pane, kept between `min` and `max`. Double-click restores `initial`.
 *
 * A drag measures the parent once, when it starts, and sets `fraction` at most once per animation frame: the
 * pointer moves more often than the screen paints, and each write lays out both panes again.
 */
@Directive({
  selector: '[oxSplitHandle]',
  host: {
    role: 'separator',
    tabindex: '0',
    'aria-orientation': 'horizontal',
    'aria-label': 'Resize Editor and Results',
    'aria-valuemin': '0',
    'aria-valuemax': '100',
    '[attr.aria-valuenow]': 'percent()',
    '(pointerdown)': 'start($event)',
    '(pointermove)': 'move($event)',
    '(pointerup)': 'end($event)',
    '(pointercancel)': 'end($event)',
    '(dblclick)': 'fraction.set(initial())',
    '(keydown.arrowup)': 'nudge($event, -1)',
    '(keydown.arrowdown)': 'nudge($event, 1)',
  },
})
export class SplitHandleDirective {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  /** The top pane's share of the parent's height, from 0 to 1. Two-way. */
  readonly fraction = model(0.5);
  readonly min = input(0.15);
  readonly max = input(0.85);
  /** What double-click goes back to. */
  readonly initial = input(0.5);

  private readonly percent = computed(() => Math.round(this.fraction() * 100));
  /** The parent's top and height while a drag is on; null otherwise. */
  private dragBox: { top: number; height: number } | null = null;
  private pendingFraction: number | null = null;
  private frame: number | null = null;

  private start(event: PointerEvent): void {
    const parent = this.host.nativeElement.parentElement;
    if (event.button !== 0 || parent === null) {
      return;
    }
    event.preventDefault();
    const { top, height } = parent.getBoundingClientRect();
    this.dragBox = { top, height };
    this.host.nativeElement.setPointerCapture(event.pointerId);
  }

  private move(event: PointerEvent): void {
    const box = this.dragBox;
    if (box === null || box.height === 0) {
      return;
    }
    this.pendingFraction = this.clamp((event.clientY - box.top) / box.height);
    this.frame ??= requestAnimationFrame(() => this.applyPending());
  }

  private end(event: PointerEvent): void {
    if (this.dragBox === null) {
      return;
    }
    this.dragBox = null;
    this.host.nativeElement.releasePointerCapture(event.pointerId);
    if (this.frame !== null) {
      cancelAnimationFrame(this.frame);
    }
    this.applyPending();
  }

  private applyPending(): void {
    this.frame = null;
    if (this.pendingFraction !== null) {
      this.fraction.set(this.pendingFraction);
      this.pendingFraction = null;
    }
  }

  private nudge(event: Event, direction: number): void {
    event.preventDefault();
    this.fraction.set(this.clamp(this.fraction() + direction * KEY_STEP));
  }

  private clamp(value: number): number {
    return Math.min(this.max(), Math.max(this.min(), value));
  }
}
