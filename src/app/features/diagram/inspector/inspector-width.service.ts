import { Service, effect, signal } from '@angular/core';

const STORAGE_KEY = 'oxbow.diagramInspectorWidth';

/**
 * The diagram inspector's width in pixels, the same for every diagram tab and remembered across launches. `initial`
 * matches `--size-diagram-inspector`; dragging its edge wider shows names and references the default width cuts.
 */
@Service()
export class InspectorWidthService {
  readonly limits = { min: 260, max: 640, initial: 300 } as const;
  readonly width = signal(this.readStored());

  constructor() {
    effect(() => this.store(this.width()));
  }

  /** The remembered width, or the default when storage is empty, unreadable or out of bounds. */
  private readStored(): number {
    try {
      const stored = Number(localStorage.getItem(STORAGE_KEY));
      const inBounds = stored >= this.limits.min && stored <= this.limits.max;
      return inBounds ? stored : this.limits.initial;
    } catch {
      return this.limits.initial;
    }
  }

  private store(width: number): void {
    try {
      localStorage.setItem(STORAGE_KEY, String(width));
    } catch {
      // Storage is a convenience: without it the width resets on the next launch.
    }
  }
}
