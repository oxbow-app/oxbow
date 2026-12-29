import { Directive, ElementRef, inject, input, output } from '@angular/core';
import { SidebarSectionId } from '@sidebar/models/sidebar-layout';

/** How far an arrow key moves the divider, in pixels (one row). */
const KEY_STEP = 28;

type Drag = {
  pointerId: number;
  startY: number;
  /** Heights of every expanded section when the drag began, by id. */
  heights: Map<SidebarSectionId, number>;
  min: number;
};

/**
 * The divider between two expanded sidebar sections: drag it (or focus it and press ↑/↓) to move height
 * from one to the other; double-click shares the height equally again.
 *
 * The sections' flex weights are CSS variables on the sidebar (`--grow-<id>`). While dragging, this writes
 * them straight to the sidebar's style, in pixels, so no change detection runs per pointer move; `resized`
 * reports the final weights once, when the drag ends. Sections are found as `[data-section]` siblings with
 * `data-expanded`.
 */
@Directive({
  selector: '[appSectionDivider]',
  host: {
    role: 'separator',
    tabindex: '0',
    'aria-orientation': 'horizontal',
    '[attr.aria-label]': '"Resize " + labels()',
    '(pointerdown)': 'start($event)',
    '(pointermove)': 'move($event)',
    '(pointerup)': 'end($event)',
    '(pointercancel)': 'end($event)',
    '(dblclick)': 'reset.emit()',
    '(keydown.arrowup)': 'nudge($event, -1)',
    '(keydown.arrowdown)': 'nudge($event, 1)',
  },
})
export class SectionDividerDirective {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  /** The expanded section above the divider. */
  readonly above = input.required<SidebarSectionId>();
  /** The expanded section below it. */
  readonly below = input.required<SidebarSectionId>();
  /** For the accessible name, e.g. "Tables and Views". */
  readonly labels = input('');

  /** The weights of every expanded section after a drag or a key press. */
  readonly resized = output<Partial<Record<SidebarSectionId, number>>>();
  /** Double-click: give the expanded sections equal shares. */
  readonly reset = output<void>();

  private drag: Drag | null = null;

  private start(event: PointerEvent): void {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    this.host.nativeElement.setPointerCapture(event.pointerId);
    this.drag = { pointerId: event.pointerId, startY: event.clientY, ...this.measure() };
  }

  private move(event: PointerEvent): void {
    if (this.drag === null) {
      return;
    }
    this.apply(this.drag, event.clientY - this.drag.startY);
  }

  private end(event: PointerEvent): void {
    const drag = this.drag;
    if (drag === null) {
      return;
    }
    this.drag = null;
    this.host.nativeElement.releasePointerCapture(event.pointerId);
    this.resized.emit(this.apply(drag, event.clientY - drag.startY));
  }

  private nudge(event: Event, direction: number): void {
    event.preventDefault();
    const measured = this.measure();
    const drag: Drag = { pointerId: -1, startY: 0, ...measured };
    this.resized.emit(this.apply(drag, direction * KEY_STEP));
  }

  /** Writes the weights for a divider moved by `delta` pixels and returns them. */
  private apply(drag: Drag, delta: number): Partial<Record<SidebarSectionId, number>> {
    const above = drag.heights.get(this.above()) ?? 0;
    const below = drag.heights.get(this.below()) ?? 0;
    const total = above + below;
    const nextAbove = Math.min(total - drag.min, Math.max(drag.min, above + delta));
    const weights: Partial<Record<SidebarSectionId, number>> = Object.fromEntries(drag.heights);
    weights[this.above()] = nextAbove;
    weights[this.below()] = total - nextAbove;
    const sidebar = this.host.nativeElement.parentElement;
    for (const [id, weight] of Object.entries(weights)) {
      sidebar?.style.setProperty(`--grow-${id}`, String(weight));
    }
    return weights;
  }

  private measure(): Pick<Drag, 'heights' | 'min'> {
    const sidebar = this.host.nativeElement.parentElement;
    const heights = new Map<SidebarSectionId, number>();
    let min = 0;
    for (const section of sidebar?.querySelectorAll<HTMLElement>(':scope > [data-expanded]') ??
      []) {
      const id = section.dataset['section'] as SidebarSectionId | undefined;
      if (id === undefined) {
        continue;
      }
      heights.set(id, section.getBoundingClientRect().height);
      min = Math.max(min, parseFloat(getComputedStyle(section).minHeight) || 0);
    }
    return { heights, min };
  }
}
