import { Service, signal } from '@angular/core';

/**
 * Which Structure sections are folded, by heading, shared by every table tab so a section folded once stays
 * folded on the next table. The DDL starts folded: the tables above already say what it says, and it is the
 * longest part of the view.
 */
@Service()
export class StructureSectionsService {
  private readonly folded = signal<ReadonlySet<string>>(new Set(['DDL']));

  isFolded(heading: string): boolean {
    return this.folded().has(heading);
  }

  toggle(heading: string): void {
    this.folded.update((folded) => {
      const next = new Set(folded);
      if (!next.delete(heading)) {
        next.add(heading);
      }
      return next;
    });
  }
}
