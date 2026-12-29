import { Component, DestroyRef, inject, input, signal } from '@angular/core';
import { LucideCheck, LucideCopy } from '@lucide/angular';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlViewerComponent } from '@editor/sql-viewer/sql-viewer.component';
import { CLIPBOARD } from '@shared/clipboard/clipboard.token';
import { ButtonComponent } from '@shared/button/button.component';

/** How long Copy shows "Copied". */
const COPIED_MS = 1500;

/**
 * Read-only SQL that pending grid edits would run, highlighted for the engine, with a Copy button. While the
 * SQL is loading, or when there is none to show, `message` says why instead.
 */
@Component({
  selector: 'app-sql-preview',
  imports: [SqlViewerComponent, ButtonComponent, LucideCopy, LucideCheck],
  templateUrl: './sql-preview.component.html',
  styleUrl: './sql-preview.component.css',
})
export class SqlPreviewComponent {
  readonly engine = input.required<EngineKind>();
  /** The statements, each ending in `;`; `null` while there is nothing to show. */
  readonly sql = input<string | null>(null);
  /** Shown instead of the SQL: loading, no change, or why the SQL could not be built. */
  readonly message = input<string | null>(null);
  /** The message is an error. */
  readonly failed = input(false);

  private readonly clipboard = inject(CLIPBOARD);
  private readonly copied = signal(false);
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    inject(DestroyRef).onDestroy(() => clearTimeout(this.timer));
  }

  private async copy(): Promise<void> {
    const sql = this.sql();
    if (sql === null) {
      return;
    }
    try {
      await this.clipboard(sql);
    } catch {
      // Clipboard access denied: the SQL stays selectable in the viewer.
      return;
    }
    clearTimeout(this.timer);
    this.copied.set(true);
    this.timer = setTimeout(() => this.copied.set(false), COPIED_MS);
  }
}
