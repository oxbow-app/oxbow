import { Component, DestroyRef, inject, input, signal } from '@angular/core';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlViewerComponent } from '@editor/sql-viewer/sql-viewer.component';
import { ButtonComponent } from '@shared/button/button.component';
import { StructureSectionComponent } from '@structure/sections/structure-section/structure-section.component';

/** How long Copy shows "Copied" after a successful copy. */
const COPIED_FEEDBACK_MS = 1500;

/** A read-only, highlighted SQL script (the DDL, or a view's definition) with a Copy button. */
@Component({
  selector: 'app-ddl-block',
  imports: [ButtonComponent, SqlViewerComponent, StructureSectionComponent],
  templateUrl: './ddl-block.component.html',
  styleUrl: './ddl-block.component.css',
})
export class DdlBlockComponent {
  readonly heading = input.required<string>();
  readonly sql = input.required<string>();
  readonly engine = input.required<EngineKind>();

  private readonly copied = signal(false);
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    inject(DestroyRef).onDestroy(() => clearTimeout(this.timer));
  }

  private async copy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(this.sql());
    } catch {
      // Clipboard access denied: the text stays selectable in the viewer (⌘A, ⌘C), so nothing else to do.
      return;
    }
    this.copied.set(true);
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.copied.set(false), COPIED_FEEDBACK_MS);
  }
}
