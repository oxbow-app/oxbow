import { Component, computed, inject, input, resource, signal } from '@angular/core';
import { LucideCheck, LucideCopy } from '@lucide/angular';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlViewerComponent } from '@editor/sql-viewer/sql-viewer.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { SqlFormatCacheService } from '@mcp/activity/sql-format-cache.service';

/** How long the copy button shows its check after copying. */
const COPIED_MS = 1500;

/**
 * The SQL of one agent call: laid out one clause per line, as Format SQL would (agents send it on one line), with
 * a button that copies it as the agent sent it. SQL the formatter cannot read shows as sent.
 */
@Component({
  selector: 'app-mcp-activity-sql',
  imports: [SqlViewerComponent, IconButtonComponent, LucideCheck, LucideCopy],
  templateUrl: './mcp-activity-sql.component.html',
  styleUrl: './mcp-activity-sql.component.css',
})
export class McpActivitySqlComponent {
  readonly sql = input.required<string>();
  readonly engine = input.required<EngineKind>();

  private readonly formats = inject(SqlFormatCacheService);
  private readonly formatted = resource({
    params: () => ({ sql: this.sql(), engine: this.engine() }),
    loader: ({ params }) => this.formats.format(params.engine, params.sql),
  });
  /**
   * The SQL laid out: from the cache at once when it was formatted before (Settings formats the log's when it
   * opens), else as sent until it is.
   */
  private readonly text = computed(
    () =>
      this.formats.get(this.engine(), this.sql()) ??
      (this.formatted.hasValue() ? this.formatted.value() : this.sql()),
  );
  private readonly copied = signal(false);
  private copiedTimer: ReturnType<typeof setTimeout> | undefined;

  private async copy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(this.sql());
    } catch {
      // Clipboard access denied: the SQL stays selectable in the viewer (⌘A, ⌘C).
      return;
    }
    this.copied.set(true);
    clearTimeout(this.copiedTimer);
    this.copiedTimer = setTimeout(() => this.copied.set(false), COPIED_MS);
  }
}
