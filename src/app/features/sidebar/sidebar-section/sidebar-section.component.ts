import { Component, input, output } from '@angular/core';
import { LucideChevronDown } from '@lucide/angular';

/**
 * One sidebar section (Tables, Views, Queries): a 28px header with a disclosure chevron, the title and a
 * count, icon buttons projected as `[sectionActions]` that show on hover or focus, and a body that scrolls
 * on its own. The parent decides how tall it is (see `SidebarComponent`).
 */
@Component({
  selector: 'app-sidebar-section',
  imports: [LucideChevronDown],
  templateUrl: './sidebar-section.component.html',
  styleUrl: './sidebar-section.component.css',
})
export class SidebarSectionComponent {
  readonly heading = input.required<string>();
  /** Shown faint after the title; undefined while unknown. */
  readonly count = input<number>();
  /** While filtering, the unfiltered count: the header then reads "count/total". */
  readonly total = input<number>();
  readonly collapsed = input(false);
  /** The header was clicked (or Space/Enter on it): collapse or expand. */
  readonly toggled = output<void>();
  /** A right-click on the header, which the parent may answer with a menu. */
  readonly headerContextMenu = output<MouseEvent>();

  private readonly bodyId = `sidebar-section-${crypto.randomUUID()}`;
}
