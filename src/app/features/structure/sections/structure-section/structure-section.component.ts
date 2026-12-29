import { Component, computed, inject, input } from '@angular/core';
import { LucideChevronDown } from '@lucide/angular';
import { StructureSectionsService } from '@structure/structure-sections.service';

/**
 * One section of the Structure view: a heading with a count and optional actions, then the projected
 * table. The heading folds and unfolds it, like a sidebar section; an empty section is only its heading and
 * `emptyText`, with nothing to unfold.
 * `<app-structure-section heading="Indexes" [count]="n" emptyText="No indexes."><table>…</table></app-structure-section>`
 */
@Component({
  selector: 'app-structure-section',
  imports: [LucideChevronDown],
  templateUrl: './structure-section.component.html',
  styleUrl: './structure-section.component.css',
  host: { role: 'region', '[attr.aria-labelledby]': 'headingId' },
})
export class StructureSectionComponent {
  private readonly sections = inject(StructureSectionsService);

  readonly heading = input.required<string>();
  /** Items listed; `null` hides the count (a section that always has content, like DDL). */
  readonly count = input<number | null>(null);
  readonly emptyText = input('');

  private readonly folded = computed(() => this.sections.isFolded(this.heading()));
  private readonly headingId = `structure-section-${crypto.randomUUID()}`;
  private readonly bodyId = `${this.headingId}-body`;
}
