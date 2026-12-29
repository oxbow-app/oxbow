import { Component, computed, effect, input, signal } from '@angular/core';
import { LucideBan, LucideCircleCheck, LucideEye, LucideTriangleAlert } from '@lucide/angular';
import { McpActivitySqlComponent } from '@mcp/activity/mcp-activity-sql/mcp-activity-sql.component';
import { McpActivityItem } from '@mcp/models/mcp-activity-feed';

/** How many calls the list draws at first, and how many more each frame after, so a long log opens at once. */
const FIRST_DRAWN = 20;
const DRAWN_PER_FRAME = 30;

/**
 * Tool calls as a list: who called which tool, its SQL, what came of it and when. Used by the Activity block of
 * Settings and by the Agent panel, which leaves out the connection (it shows one).
 */
@Component({
  selector: 'app-mcp-activity-list',
  imports: [McpActivitySqlComponent, LucideBan, LucideCircleCheck, LucideEye, LucideTriangleAlert],
  templateUrl: './mcp-activity-list.component.html',
  styleUrl: './mcp-activity-list.component.css',
})
export class McpActivityListComponent {
  readonly items = input.required<readonly McpActivityItem[]>();
  /** Whether each call says which connection it was on. */
  readonly showConnection = input(true);
  /** Whether the list draws its own top rule; off where a pinned head above it draws one. */
  readonly ruled = input(true);

  /**
   * Each call's SQL is highlighted, so drawing a few hundred at once holds the window for a moment: the first
   * ones are drawn at once and the rest a frame at a time.
   */
  private readonly drawn = signal(FIRST_DRAWN);
  private readonly shown = computed(() => this.items().slice(0, this.drawn()));

  constructor() {
    effect((onCleanup) => {
      const drawn = this.drawn();
      if (drawn >= this.items().length) {
        return;
      }
      const frame = requestAnimationFrame(() => this.drawn.set(drawn + DRAWN_PER_FRAME));
      onCleanup(() => cancelAnimationFrame(frame));
    });
  }
}
