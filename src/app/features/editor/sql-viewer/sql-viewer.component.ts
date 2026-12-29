import {
  afterNextRender,
  Component,
  DestroyRef,
  effect,
  ElementRef,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { loadSqlViewer } from '@editor/codemirror/load-sql-viewer';
import { SqlViewerHandle } from '@editor/models/sql-viewer-handle';

/**
 * Read-only SQL with the editor's highlighting and theme: a CodeMirror wrapper loaded on demand. Text can be
 * selected, copied and searched (⌘F), not edited. It grows with its text; the page around it scrolls.
 */
@Component({
  selector: 'ox-sql-viewer',
  templateUrl: './sql-viewer.component.html',
  styleUrl: './sql-viewer.component.css',
})
export class SqlViewerComponent {
  private readonly mountPoint = viewChild.required<ElementRef<HTMLElement>>('mountPoint');
  private readonly handle = signal<SqlViewerHandle | undefined>(undefined);
  private destroyed = false;

  readonly engine = input.required<EngineKind>();
  readonly text = input.required<string>();
  /** Wraps long lines instead of scrolling them sideways. Read once, when the viewer loads. */
  readonly wrapLines = input(false);

  constructor() {
    afterNextRender(() => void this.mount());
    inject(DestroyRef).onDestroy(() => {
      this.destroyed = true;
      this.handle()?.destroy();
    });
    effect(() => this.handle()?.setText(this.text()));
  }

  private async mount(): Promise<void> {
    const handle = await loadSqlViewer({
      parent: this.mountPoint().nativeElement,
      text: this.text(),
      engine: this.engine(),
      wrapLines: this.wrapLines(),
    });
    if (this.destroyed) {
      handle.destroy();
      return;
    }
    this.handle.set(handle);
  }
}
